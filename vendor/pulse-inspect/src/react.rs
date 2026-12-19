//! Recognize the stable, literal Kotlin ReactNativeVersion.VERSION map.
//! Never run code. Unknown layouts, missing keys and prereleases are omitted.

use apkscope::{Dex, dex::ids::StringIdx};

const CLASS: &[u8] = b"Lcom/facebook/react/modules/systeminfo/ReactNativeVersion;";

pub(super) fn from_dex(data: &[u8], dex: &Dex<'_>) -> Option<String> {
    let class = dex.class_by_descriptor(CLASS)?;
    let methods = class.data().ok()??;
    let initializer = methods.methods().take(32).flatten().find(|m| {
        dex.methods().get(m.index.0 as usize).is_some_and(|id| {
            id.class_idx() == class.type_idx()
                && dex
                    .string(id.name_idx())
                    .is_ok_and(|n| n.raw() == b"<clinit>")
        })
    })?;
    let code = dex.code_at(initializer.code_off).ok()?;
    if code.is_clamped() || code.declared_insns_size() > 512 || code.tries_size() != 0 {
        return None;
    }
    let start = code.insns_offset();
    let instructions = data.get(start..start + code.declared_insns_size() as usize * 2)?;
    read_map(
        instructions,
        |idx| match dex.string(StringIdx(u32::from(idx))).ok()?.raw() {
            b"major" => Some(0),
            b"minor" => Some(1),
            b"patch" => Some(2),
            b"prerelease" => Some(3),
            _ => None,
        },
        |idx| {
            let method = dex.methods().get(idx as usize)?;
            match (
                dex.type_descriptor(method.class_idx()).ok()?.raw(),
                dex.string(method.name_idx()).ok()?.raw(),
            ) {
                (b"Ljava/lang/Integer;", b"valueOf") => Some(Call::BoxInt),
                (b"Lkotlin/TuplesKt;", b"to") => Some(Call::Pair),
                (b"Lkotlin/collections/MapsKt;", b"mapOf") => Some(Call::Map),
                _ => None,
            }
        },
    )
}
enum Call {
    BoxInt,
    Pair,
    Map,
}
#[derive(Clone, Copy)]
enum Literal {
    Unknown,
    Number(u16),
    Key(usize),
    Boxed(u16),
}
fn read_map(
    mut data: &[u8],
    key: impl Fn(u16) -> Option<usize>,
    call: impl Fn(u16) -> Option<Call>,
) -> Option<String> {
    use Literal::*;
    let mut values = [None; 4];
    let mut regs = [Unknown; 256];
    let mut result = Unknown;
    let mut map = false;
    while !data.is_empty() {
        let (&op, &reg) = (data.first()?, data.get(1)?);
        let dst = reg as usize;
        let arg = || Some(u16::from_le_bytes(data.get(2..4)?.try_into().ok()?));
        let previous = std::mem::replace(&mut result, Unknown);
        let width = match op {
            0x12 => {
                regs[dst & 15] = if reg < 128 {
                    Number(u16::from(reg >> 4))
                } else {
                    Unknown
                };
                2
            }
            0x13 => {
                let v = arg()?;
                regs[dst] = if v <= 32767 { Number(v) } else { Unknown };
                4
            }
            0x1a => {
                regs[dst] = Key(key(arg()?)?);
                4
            }
            0x0c => {
                regs[dst] = previous;
                2
            }
            0x22 => {
                regs[dst] = Unknown;
                4
            }
            0x23 => {
                regs[dst & 15] = Unknown;
                4
            }
            0x69 | 0x4d => 4,
            0x70 => 6,
            0x71 => {
                let args = *data.get(4)? as usize;
                let first = regs[args & 15];
                let second = regs[args >> 4];
                match (call(arg()?)?, reg >> 4, first, second) {
                    (Call::BoxInt, 1, Number(v), _) => result = Boxed(v),
                    (Call::Pair, 2, Key(k), v) => {
                        let value = match (k, v) {
                            (0..=2, Boxed(v)) => v,
                            (3, Number(0)) => 0,
                            _ => return None,
                        };
                        if values.get_mut(k)?.replace(value).is_some() {
                            return None;
                        }
                    }
                    (Call::Map, 1, _, _) if values.iter().all(Option::is_some) => map = true,
                    _ => return None,
                }
                6
            }
            0x0e if map && data.len() == 2 => {
                return Some(format!("{}.{}.{}", values[0]?, values[1]?, values[2]?));
            }
            _ => return None,
        };
        data = data.get(width..)?;
    }
    None
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn literal_map_needs_all_keys_and_matching_calls() {
        let mut code = vec![];
        for (i, v) in [0, 81, 6, 0].into_iter().enumerate() {
            code.extend([0x1a, 1, i as u8, 0, 0x13, 2, v, 0]);
            if i < 3 {
                code.extend([0x71, 0x10, 0, 0, 2, 0, 0x0c, 2]);
            }
            code.extend([0x71, 0x20, 1, 0, 0x21, 0]);
        }
        code.extend([0x71, 0x10, 2, 0, 0, 0, 0x0e, 0]);
        let read = |b: &[u8]| {
            read_map(
                b,
                |i| Some(i as usize),
                |i| match i {
                    0 => Some(Call::BoxInt),
                    1 => Some(Call::Pair),
                    2 => Some(Call::Map),
                    _ => None,
                },
            )
        };
        assert_eq!(read(&code).as_deref(), Some("0.81.6"));
        for end in 0..code.len() {
            assert!(read(&code[..end]).is_none())
        }
        code[2] = 1;
        assert!(read(&code).is_none());
    }
}
