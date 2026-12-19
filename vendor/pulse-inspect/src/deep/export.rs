//! Keep large method lists compact until serialization. The same validated parsers
//! back the browsable Document view. Finish validation before writing any bytes.
use super::*;
use crate::{InspectError, InspectResult, PulseInspect};
use serde::ser::SerializeSeq;
#[derive(Serialize)]
struct Report<'a> {
    path: &'a str,
    items: Rows<'a>,
    diagnostics: &'a [String],
}
struct Rows<'a>(&'a Document, Vec<Extra<'a>>);
enum Extra<'a> {
    Method(&'a str, usize, usize),
    #[cfg(feature = "react")]
    Function(usize, js::FunctionFields),
}
#[derive(Serialize)]
struct Row<'a, T> {
    kind: &'static str,
    name: &'a str,
    fields: T,
    links: [String; 1],
}
#[derive(Serialize)]
struct Method {
    class: usize,
    params: usize,
}
impl Serialize for Rows<'_> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        let mut seq = s.serialize_seq(Some(self.0.items.len() + self.1.len()))?;
        for item in &self.0.items {
            seq.serialize_element(item)?
        }
        for extra in &self.1 {
            match extra {
                Extra::Method(name, class, params) => seq.serialize_element(&Row {
                    kind: "method",
                    name,
                    fields: Method {
                        class: *class,
                        params: *params,
                    },
                    links: [format!("#class:{class}")],
                })?,
                #[cfg(feature = "react")]
                Extra::Function(i, fields) => seq.serialize_element(&Row {
                    kind: "function",
                    name: &self.0.items[i + 1].name,
                    fields,
                    links: [format!("#string:{i}")],
                })?,
            }
        }
        seq.end()
    }
}
fn charge(d: &mut Document, count: usize, bytes: usize) -> Result<()> {
    d.cost += bytes;
    if d.items.len() + count >= MAX || d.cost > 128 << 20 {
        return Err("document record or storage limit".into());
    }
    Ok(())
}
impl PulseInspect {
    /// Export a root document directly to JSON. Avoid retaining a map per method.
    pub fn export_json(&mut self, path: &str, w: impl Write) -> InspectResult<()> {
        let data = self.read(path)?;
        let write_error = |e: serde_json::Error| InspectError::Io(e.into());
        let mut d = Document {
            path: path.into(),
            cost: 128 + path.len(),
            ..Default::default()
        };
        let mut extra = Vec::new();
        self.config.emit(crate::Stage::Parsing)?;
        if path.rsplit('/').next() == Some("global-metadata.dat") {
            managed::metadata(&data, &mut d, |d, name, class, params| {
                charge(d, extra.len(), name.len() + 264)?;
                extra.push(Extra::Method(name, class, params));
                Ok(())
            })
            .map_err(InspectError::Invalid)?;
        } else if cfg!(feature = "react") && data.starts_with(&0x1F1903C103BC1FC6u64.to_le_bytes())
        {
            #[cfg(feature = "react")]
            js::inventory(&data, &mut d, |d, i, fields| {
                charge(d, extra.len(), d.items[i + 1].name.len() + 392)?;
                extra.push(Extra::Function(i, fields));
                Ok(())
            })
            .map_err(InspectError::Invalid)?;
        } else {
            d = parse_member(path, data.into(), self.budget()).map_err(InspectError::Invalid)?;
        }
        self.config.emit(crate::Stage::Ready)?;
        serde_json::to_writer(
            w,
            &Report {
                path,
                items: Rows(&d, extra),
                diagnostics: &d.diagnostics,
            },
        )
        .map_err(write_error)
    }
}
