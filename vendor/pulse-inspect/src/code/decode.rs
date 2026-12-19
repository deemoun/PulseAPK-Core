use super::*;
use capstone::prelude::*;
use iced_x86::Formatter;
use yaxpeax_arch::{Decoder, U8Reader};
/// Syntax class of an instruction fragment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum TokenKind {
    /// Instruction name.
    Mnemonic,
    /// Register.
    Register,
    /// Number or address.
    Immediate,
    /// Whitespace and separators.
    Punctuation,
    /// Modifier or unclassified operand.
    Text,
}
/// UTF-8 byte range into the instruction text.
#[derive(Debug, Serialize)]
pub struct Token {
    /// Rendering class.
    pub kind: TokenKind,
    /// Inclusive start.
    pub start: usize,
    /// Exclusive end.
    pub end: usize,
}
/// A single row shared by assembly and hex views.
#[derive(Debug, Serialize)]
pub struct Instruction {
    /// File offset.
    pub offset: u64,
    /// ELF virtual address.
    pub address: u64,
    /// Exact encoded bytes.
    pub bytes: Vec<u8>,
    /// Assembly text.
    pub text: String,
    /// Highlight spans.
    pub tokens: Vec<Token>,
    /// Broad instruction category for localized explanations.
    pub category: &'static str,
    /// False for raw fallback bytes.
    pub valid: bool,
}
fn classify(s: &str) -> TokenKind {
    let low = s.to_ascii_lowercase();
    let s = low.as_str();
    if s.starts_with(|c: char| c.is_ascii_digit()) {
        return TokenKind::Immediate;
    }
    if !s.starts_with(|c: char| c.is_ascii_alphanumeric()) {
        return TokenKind::Punctuation;
    }
    let base = s.trim_end_matches(|c: char| c.is_ascii_digit());
    if matches!(
        s,
        "sp" | "wsp"
            | "xzr"
            | "wzr"
            | "pc"
            | "lr"
            | "fp"
            | "ra"
            | "zero"
            | "gp"
            | "tp"
            | "ip"
            | "rip"
            | "eip"
            | "sil"
            | "dil"
            | "spl"
            | "bpl"
    ) || (s != base
        && matches!(
            base,
            "x" | "w"
                | "r"
                | "q"
                | "d"
                | "v"
                | "s"
                | "h"
                | "b"
                | "a"
                | "t"
                | "f"
                | "z"
                | "p"
                | "xmm"
                | "ymm"
                | "zmm"
                | "mm"
                | "k"
        ))
        || matches!(
            s.trim_start_matches(['e', 'r']),
            "ax" | "bx"
                | "cx"
                | "dx"
                | "si"
                | "di"
                | "bp"
                | "sp"
                | "al"
                | "ah"
                | "bl"
                | "bh"
                | "cl"
                | "ch"
                | "dl"
                | "dh"
        )
        || (s.starts_with('r')
            && s.ends_with(['b', 'w', 'd'])
            && s[1..s.len() - 1].parse::<u8>().is_ok())
    {
        TokenKind::Register
    } else {
        TokenKind::Text
    }
}
fn literal(raw: &[u8]) -> String {
    format!(
        ".byte {}",
        raw.iter()
            .map(|b| format!("{b:#04x}"))
            .collect::<Vec<_>>()
            .join(", ")
    )
}
pub(super) fn data(raw: &[u8], address: u64, offset: u64) -> Instruction {
    let mut line = row(literal(raw), raw, address, offset);
    line.category = "data";
    line
}
impl Instruction {
    /// Operands grouped without splitting memory references or register lists.
    pub fn operands(&self) -> Vec<&str> {
        let Some((_, args)) = self.text.split_once(char::is_whitespace) else {
            return vec![];
        };
        let mut depth = 0i32;
        args.split(|c| {
            match c {
                '[' | '{' | '(' => depth += 1,
                ']' | '}' | ')' => depth -= 1,
                _ => {}
            }
            c == ',' && depth == 0
        })
        .map(str::trim)
        .collect()
    }
}
fn row(text: String, raw: &[u8], address: u64, offset: u64) -> Instruction {
    let end = text.find(char::is_whitespace).unwrap_or(text.len());
    let m = &text[..end];
    let valid = m != ".byte";
    let category = match m {
        ".byte" => "unknown",
        "ret" | "retq" => "return",
        "call" | "bl" | "blr" | "blx" | "jal" | "jalr" => "call",
        "b" | "br" | "bx" | "cbz" | "cbnz" | "tbz" | "tbnz" | "beq" | "bne" => "branch",
        _ if m.starts_with('j') || m.starts_with("b.") => "branch",
        _ if m.starts_with("ld") || m == "pop" => "load",
        _ if m.starts_with("st") || m == "push" => "store",
        _ if m.starts_with("mov") || m == "lea" || m == "adrp" => "transfer",
        _ if m.starts_with("add") || m.starts_with("sub") || m.starts_with("mul") => "arithmetic",
        "cmp" | "test" | "cmn" => "compare",
        "nop" => "nop",
        _ => "other",
    };
    let mut tokens = vec![Token {
        kind: TokenKind::Mnemonic,
        start: 0,
        end,
    }];
    let mut start = end;
    while start < text.len() {
        let len = text[start..]
            .find(|c: char| !c.is_ascii_alphanumeric())
            .unwrap_or(text.len() - start);
        let end = start
            + if len == 0 {
                text[start..].chars().next().unwrap().len_utf8()
            } else {
                len
            };
        tokens.push(Token {
            start,
            end,
            kind: classify(&text[start..end]),
        });
        start = end;
    }
    Instruction {
        address,
        offset,
        text,
        tokens,
        valid,
        category,
        bytes: raw.to_vec(),
    }
}
/// Decode at most 4096 rows. Unknown opcodes remain visible as data.
pub fn decode(
    bytes: &[u8],
    isa: Isa,
    address: u64,
    offset: u64,
    count: usize,
) -> Result<Vec<Instruction>> {
    checked(bytes, isa, address, offset, count, None)
}
pub(super) fn checked(
    bytes: &[u8],
    isa: Isa,
    address: u64,
    offset: u64,
    count: usize,
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> Result<Vec<Instruction>> {
    let check = || {
        if cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Acquire)) {
            Err(Diagnostic::Cancelled)
        } else {
            Ok(())
        }
    };
    if !(1..=4096).contains(&count) {
        return Err(Diagnostic::Limit);
    }
    let align = match isa {
        Isa::Arm64 | Isa::Arm => 4,
        Isa::X86 | Isa::X64 => 1,
        _ => 2,
    };
    if !address.is_multiple_of(align as u64)
        || address.checked_add(bytes.len() as u64).is_none()
        || offset.checked_add(bytes.len() as u64).is_none()
    {
        return Err(Diagnostic::Range);
    }
    let cs = match isa {
        Isa::Arm | Isa::Thumb => Some(
            Capstone::new()
                .arm()
                .mode(if isa == Isa::Arm {
                    arch::arm::ArchMode::Arm
                } else {
                    arch::arm::ArchMode::Thumb
                })
                .build(),
        ),
        Isa::RiscV32 | Isa::RiscV64 => Some(
            Capstone::new()
                .riscv()
                .mode(if isa == Isa::RiscV32 {
                    arch::riscv::ArchMode::RiscV32
                } else {
                    arch::riscv::ArchMode::RiscV64
                })
                .extra_mode([arch::riscv::ArchExtraMode::RiscVC].into_iter())
                .build(),
        ),
        _ => None,
    }
    .transpose()
    .map_err(|_| Diagnostic::Architecture)?;
    let arm64 = yaxpeax_arm::armv8::a64::InstDecoder::default();
    let mut x86 = matches!(isa, Isa::X86 | Isa::X64).then(iced_x86::IntelFormatter::new);
    let mut out = Vec::with_capacity(count);
    let mut i = 0;
    while i < bytes.len() && out.len() < count {
        check()?;
        let b = &bytes[i..];
        let va = address + i as u64;
        let decoded = if let Some(cs) = &cs {
            let mut iter = cs.disasm_iter(b, va).map_err(|_| Diagnostic::Invalid)?;
            while out.len() < count
                && let Some(ins) = iter.next()
            {
                check()?;
                let mut text = ins.mnemonic().unwrap_or("").to_owned();
                if let Some(args) = ins.op_str().filter(|a| !a.is_empty()) {
                    text.push(' ');
                    text.push_str(args);
                }
                out.push(row(
                    text,
                    ins.bytes(),
                    address + i as u64,
                    offset + i as u64,
                ));
                i += ins.bytes().len();
            }
            if i == bytes.len() || out.len() == count {
                break;
            }
            None
        } else if let Some(fmt) = x86.as_mut() {
            let mut dec = iced_x86::Decoder::with_ip(
                if isa == Isa::X86 { 32 } else { 64 },
                b,
                va,
                iced_x86::DecoderOptions::NONE,
            );
            while out.len() < count && dec.can_decode() {
                check()?;
                let ins = dec.decode();
                if ins.is_invalid() {
                    break;
                }
                let mut text = String::new();
                fmt.format(&ins, &mut text);
                out.push(row(
                    text,
                    &bytes[i..i + ins.len()],
                    address + i as u64,
                    offset + i as u64,
                ));
                i += ins.len();
            }
            if i == bytes.len() || out.len() == count {
                break;
            }
            None
        } else {
            arm64
                .decode(&mut U8Reader::new(b))
                .ok()
                .map(|ins| (ins.to_string(), 4))
        };
        let (text, n) = decoded.unwrap_or_else(|| {
            (
                literal(&bytes[i..i + align.min(bytes.len() - i)]),
                align.min(bytes.len() - i),
            )
        });
        out.push(row(
            text,
            &bytes[i..i + n],
            address + i as u64,
            offset + i as u64,
        ));
        i += n;
    }
    Ok(out)
}
