use super::*;
use hermes_rs::{InstructionParser, v89, v90, v93, v94, v95, v96};
use oxc_ast::ast::CallExpression;
use oxc_ast_visit::{Visit, walk};

struct Header {
    version: usize,
    functions: usize,
    strings: usize,
    table: usize,
    overflow: usize,
    pool: usize,
    len: usize,
}
impl Header {
    fn parse(b: &[u8]) -> Result<Self> {
        if !b.starts_with(&0x1F1903C103BC1FC6u64.to_le_bytes())
            || !matches!(word(b, 8)?, 89 | 90 | 93..=96)
        {
            return Err("unsupported HBC (expected 89, 90, 93–96)".into());
        }
        if word(b, 32)? != b.len() || b.len() > u32::MAX as usize {
            return Err("HBC size mismatch".into());
        }
        let functions = word(b, 40)?;
        let strings = word(b, 52)?;
        if functions + strings >= MAX {
            return Err("HBC record limit".into());
        }
        let table = 128 + 16 * functions + 4 * (word(b, 44)? + word(b, 48)?);
        let overflow = table + 4 * strings;
        let pool = overflow + 8 * word(b, 56)?;
        let len = word(b, 60)?;
        slice(b, pool, len)?;
        Ok(Self {
            version: word(b, 8)?,
            functions,
            strings,
            table,
            overflow,
            pool,
            len,
        })
    }
    fn string(&self, b: &[u8], i: usize) -> Result<String> {
        if i >= self.strings {
            return Err("invalid HBC string index".into());
        }
        let x = word(b, self.table + 4 * i)?;
        let mut off = (x >> 1) & 0x7fffff;
        let mut n = x >> 24;
        if n == 255 {
            let p = self.overflow + off * 8;
            if p >= self.pool {
                return Err("overflow string index".into());
            }
            off = word(b, p)?;
            n = word(b, p + 4)?;
        }
        let data = slice(b, self.pool, self.len)?;
        if x & 1 == 0 {
            Ok(String::from_utf8_lossy(slice(data, off, n)?).into_owned())
        } else {
            Ok(char::decode_utf16(
                slice(data, off, 2 * n)?
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|s| u16::from_le_bytes([s[0], s[1]])),
            )
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect())
        }
    }
    fn function(&self, b: &[u8], i: usize) -> Result<(usize, usize, usize, usize)> {
        if i >= self.functions {
            return Err("function index out of range".into());
        }
        let p = 128 + 16 * i;
        let a = word(b, p)?;
        let z = word(b, p + 4)?;
        let (off, n, params, name) = if word(b, p + 12)? & (1 << 29) != 0 {
            let addr = ((word(b, p + 8)? & 0xffff) << 16) | (a & 65535);
            (
                word(b, addr)?,
                word(b, addr + 8)?,
                word(b, addr + 4)?,
                word(b, addr + 12)?,
            )
        } else {
            (a & 0x1ffffff, z & 32767, a >> 25, z >> 15)
        };
        slice(b, off, n)?;
        Ok((off, n, params, name))
    }
}
pub(super) fn hermes(b: &[u8], d: &mut Document) -> Result<()> {
    inventory(b, d, |d, name, fields| {
        let label = d.items[name + 1].name.clone();
        d.add(
            "function",
            label,
            serde_json::to_value(fields).map_err(|e| e.to_string())?,
        )?
        .links
        .push(format!("#string:{name}"));
        Ok(())
    })
}
#[derive(Serialize)]
pub(super) struct FunctionFields {
    bytes: usize,
    index: usize,
    offset: usize,
    parameters_including_this: usize,
}
pub(super) fn inventory(
    b: &[u8],
    d: &mut Document,
    mut record: impl FnMut(&mut Document, usize, FunctionFields) -> Result<()>,
) -> Result<()> {
    let h = Header::parse(b)?;
    d.add("hermes",format!("HBC {}",h.version),json!({"functions":h.functions,"strings":h.strings,"entry":word(b,36)?,"debug_offset":word(b,104)?}))?;
    for i in 0..h.strings {
        d.add("string", h.string(b, i)?, json!(i))?;
    }
    for i in 0..h.functions {
        let (offset, bytes, params, name) = h.function(b, i)?;
        let label = &d
            .items
            .get(name + 1)
            .filter(|_| name < h.strings)
            .ok_or("bad function name")?
            .name;
        if label.len() > 8192 {
            return Err("function label limit".into());
        }
        record(
            d,
            name,
            FunctionFields {
                bytes,
                index: i,
                offset,
                parameters_including_this: params,
            },
        )?;
    }
    Ok(())
}
pub(super) fn disassemble(b: &[u8], path: &str, index: usize) -> Result<Document> {
    let h = Header::parse(b)?;
    let (start, n, _, _) = h.function(b, index)?;
    let mut doc = Document {
        path: format!("{path}#function:{index}"),
        ..Default::default()
    };
    let code = slice(b, start, n)?;
    let mut pc = 0;
    while pc < n {
        let op = code[pc];
        macro_rules! read_op {
            ($module:ident) => {{
                let name = $module::op_to_str(op);
                if name == "unknown" {
                    return Err(format!("unknown opcode {op} at {pc}"));
                }
                let size = $module::op_to_instr(op).size();
                let raw = slice(code, pc, size)?;
                let ins =
                    $module::Instruction::deserialize(&mut std::io::Cursor::new(&raw[1..]), op);
                (name, size, format!("{ins:?}"))
            }};
        }
        let (name, size, decoded) = match h.version {
            89 => read_op!(v89),
            90 => read_op!(v90),
            93 => read_op!(v93),
            94 => read_op!(v94),
            95 => read_op!(v95),
            96 => read_op!(v96),
            _ => return Err("unsupported HBC".into()),
        };
        doc.add(
            "instruction",
            name,
            json!({"offset":pc,"bytes":size,"decoded":decoded}),
        )?;
        pc += size;
    }
    Ok(doc)
}
#[derive(Default)]
struct Modules {
    spans: Vec<(usize, usize, usize, usize)>,
}
impl<'a> Visit<'a> for Modules {
    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        use oxc_span::GetSpan;
        if self.spans.len() < MAX
            && it
                .callee
                .get_identifier_reference()
                .is_some_and(|id| id.name == "__d")
            && let Some(id) = it.arguments.get(1)
        {
            let s = id.span();
            self.spans.push((
                it.span.start as usize,
                it.span.end as usize,
                s.start as usize,
                s.end as usize,
            ));
        }
        walk::walk_call_expression(self, it)
    }
}
pub(super) fn javascript(name: &str, b: &[u8], d: &mut Document) -> Result<()> {
    if name.ends_with(".map") {
        let v: Value = serde_json::from_slice(b).map_err(|e| e.to_string())?;
        if v["version"] != 3 {
            return Err("expected source map v3".into());
        }
        if let Some(sections) = v["sections"].as_array() {
            for section in sections {
                if section.get("url").is_some() {
                    d.diagnostics
                        .push("External map reference left offline".into());
                    continue;
                }
                sources(&section["map"], &section["offset"], d)?;
            }
        } else {
            sources(&v, &Value::Null, d)?;
        }
        return Ok(());
    }
    if b.starts_with(&[0xe5, 0xd1, 0x0b, 0xfb]) {
        let count = word(b, 4)?;
        if count > MAX {
            return Err("RAM module limit".into());
        }
        let base = 12 + 8 * count;
        slice(b, base, word(b, 8)?)?;
        for i in 0..count {
            let off = base + word(b, 12 + i * 8)?;
            let n = word(b, 16 + i * 8)?;
            if n > 0 {
                slice(b, off, n)?;
                d.add("metro", i.to_string(), json!({"offset":off,"bytes":n}))?;
            }
        }
        return Ok(());
    }
    if b.len() > 16 << 20 {
        return Err("JavaScript exceeds 16 MiB formatting limit".into());
    }
    let text = utf(b)?;
    let allocator = oxc_allocator::Allocator::default();
    let parsed =
        oxc_parser::Parser::new(&allocator, text, oxc_span::SourceType::unambiguous()).parse();
    if let Some(e) = parsed.errors.first() {
        return Err(format!("JavaScript: {e}"));
    }
    let mut modules = Modules::default();
    modules.visit_program(&parsed.program);
    for (start, end, a, z) in modules.spans {
        d.add(
            "metro",
            &text[a..z],
            json!({"offset":start,"bytes":end-start}),
        )?;
    }
    let code = oxc_codegen::Codegen::new().build(&parsed.program).code;
    d.add("javascript", name, json!(code))?;
    Ok(())
}

fn sources(v: &Value, offset: &Value, d: &mut Document) -> Result<()> {
    if v["version"] != 3 {
        return Err("bad embedded source map".into());
    }
    let root = v["sourceRoot"].as_str().unwrap_or("");
    for (i, s) in v["sources"]
        .as_array()
        .ok_or("missing sources")?
        .iter()
        .enumerate()
    {
        d.add(
            "source",
            s.as_str().ok_or("bad source")?,
            json!({"root":root,"section":offset,"index":i,"content":v["sourcesContent"][i]}),
        )?;
    }
    Ok(())
}
pub(super) fn readable(b: &[u8], path: &str, index: usize) -> Result<Document> {
    let h = Header::parse(b)?;
    let (start, n, _, _) = h.function(b, index)?;
    let code = slice(b, start, n)?;
    let mut d = disassemble(b, path, index)?;
    let mut remaining = 8usize << 20;
    for item in &mut d.items {
        let pc = item.fields["offset"].as_u64().ok_or("offset")? as usize;
        let size = item.fields["bytes"].as_u64().ok_or("width")? as usize;
        let raw = slice(code, pc, size)?;
        let id = |p| -> Result<usize> {
            match raw.get(p..).ok_or("index")? {
                [a] => Ok(*a as usize),
                [_, _] => short(raw, p),
                [_, _, _, _] => word(raw, p),
                _ => Err("index width".into()),
            }
        };
        let string = |p| -> Result<String> {
            let i = id(p)?;
            let s = h.string(b, i)?;
            if s.len() > 4096 {
                return Ok(format!("string[{i}]"));
            }
            Ok(json!(s).to_string())
        };
        let dst = raw.get(1).copied().unwrap_or_default();
        let text = match item.name.as_str() {
            "Ret" => format!("return r{dst}"),
            "Mov" if size == 3 => format!("r{dst} = r{}", raw[2]),
            "LoadParam" | "LoadParamLong" => format!("r{dst} = argumentsWithThis[{}]", id(2)?),
            "LoadConstUInt8" => format!("r{dst} = {}", id(2)?),
            "LoadConstInt" => format!("r{dst} = {}", word(raw, 2)? as i32),
            "LoadConstString" | "LoadConstStringLongIndex" => format!("r{dst} = {}", string(2)?),
            "LoadConstTrue" | "LoadConstFalse" | "LoadConstUndefined" | "LoadConstNull" => {
                format!("r{dst} = {}", item.name[9..].to_ascii_lowercase())
            }
            "LoadConstZero" => format!("r{dst} = 0"),
            "GetById" | "GetByIdShort" | "GetByIdLong" if size >= 5 => {
                format!("r{dst} = r{}[{}]", raw[2], string(4)?)
            }
            "PutById" | "PutByIdLong" if size >= 5 => {
                format!("r{dst}[{}] = r{}", string(4)?, raw[2])
            }
            "Add" | "Sub" | "Mul" | "Div" if size == 4 => {
                let op = match item.name.as_str() {
                    "Add" => "+",
                    "Sub" => "-",
                    "Mul" => "*",
                    _ => "/",
                };
                format!("r{dst} = r{} {op} r{}", raw[2], raw[3])
            }
            _ => continue,
        };
        remaining = remaining
            .checked_sub(text.len() + 64)
            .ok_or("readable view limit")?;
        item.fields["readable"] = json!(text);
    }
    Ok(d)
}
