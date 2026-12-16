use super::{
    Point, Snapshot, StackEntry,
    wire::{Data, Result, Sizes, Wire, invalid, put},
};
use std::{collections::HashMap, io::ErrorKind};

const ACTIVITY: &str = "Lorg/pulse/fixture/MainActivity;";

struct Class {
    name: String,
    methods: HashMap<u64, String>,
}
#[derive(Clone, Copy)]
struct Location {
    class: u64,
    method: u64,
    index: u64,
}
impl Location {
    fn read(d: &mut Data, s: Sizes) -> Result<Self> {
        d.byte()?;
        Ok(Self {
            class: d.id(s.class)?,
            method: d.id(s.method)?,
            index: d.id(8)?,
        })
    }
    fn ids(self, s: Sizes) -> Vec<u8> {
        let mut args = Vec::new();
        put(&mut args, self.class, s.class);
        put(&mut args, self.method, s.method);
        args
    }
}
fn member(d: &mut Data, width: usize) -> Result<(u64, String, String)> {
    let id = d.id(width)?;
    let name = d.text()?;
    let ty = d.text()?;
    d.word()?;
    Ok((id, name, ty))
}
async fn class(w: &mut Wire, id: u64) -> Result<Class> {
    let mut args = vec![];
    put(&mut args, id, w.sizes.class);
    let name = w.call(2, 1, &args).await?.text()?;
    let name = name
        .trim_start_matches('L')
        .trim_end_matches(';')
        .replace('/', ".");
    let mut methods = HashMap::new();
    let mut d = w.call(2, 5, &args).await?;
    for _ in 0..d.count()? {
        let (id, name, _) = member(&mut d, w.sizes.method)?;
        methods.insert(id, name);
    }
    Ok(Class { name, methods })
}
async fn lines(w: &mut Wire, loc: Location) -> Result<Vec<(u64, u32)>> {
    let mut d = match w.call(6, 1, &loc.ids(w.sizes)).await {
        Ok(d) => d,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e),
    };
    d.id(8)?;
    d.id(8)?;
    (0..d.count()?).map(|_| Ok((d.id(8)?, d.word()?))).collect()
}

pub(super) struct Inspector {
    activity: u64,
    classes: HashMap<u64, Class>,
    points: Vec<(Point, Location, Option<u32>)>,
    fields: Vec<(u64, String)>,
}
impl Inspector {
    pub async fn new(w: &mut Wire) -> Result<Self> {
        let mut args = (ACTIVITY.len() as u32).to_be_bytes().to_vec();
        args.extend(ACTIVITY.as_bytes());
        let mut d = w.call(1, 2, &args).await?;
        if d.count()? != 1 || d.byte()? != 1 {
            return Err(invalid());
        }
        let activity = d.id(w.sizes.class)?;
        let main = class(w, activity).await?;
        if main.name != "org.pulse.fixture.MainActivity" {
            return Err(invalid());
        }
        let mut points = vec![];
        for point in Point::ALL {
            let method = *main
                .methods
                .iter()
                .find(|(_, name)| **name == point.name())
                .ok_or_else(invalid)?
                .0;
            let mut loc = Location {
                class: activity,
                method,
                index: 0,
            };
            loc.index = lines(w, loc)
                .await?
                .into_iter()
                .find(|(_, n)| *n == point.line())
                .ok_or_else(invalid)?
                .0;
            points.push((point, loc, None));
        }
        let mut fields = vec![];
        args.clear();
        put(&mut args, activity, w.sizes.class);
        let mut d = w.call(2, 4, &args).await?;
        for _ in 0..d.count()? {
            let (id, name, ty) = member(&mut d, w.sizes.field)?;
            if ty == "I" && matches!(name.as_str(), "count" | "displayed") {
                fields.push((id, name));
            }
        }
        Ok(Self {
            activity,
            classes: HashMap::from([(activity, main)]),
            points,
            fields,
        })
    }
    pub async fn toggle(&mut self, w: &mut Wire, point: Point) -> Result<()> {
        let (_, loc, request) = self
            .points
            .iter_mut()
            .find(|v| v.0 == point)
            .ok_or_else(invalid)?;
        if let Some(id) = *request {
            let mut args = vec![2];
            args.extend(id.to_be_bytes());
            w.call(15, 2, &args).await?;
            *request = None;
        } else {
            // BREAKPOINT, suspend only the event thread, one LocationOnly filter.
            let mut args = vec![2, 1, 0, 0, 0, 1, 7, 1];
            args.extend(loc.ids(w.sizes));
            args.extend(loc.index.to_be_bytes());
            *request = Some(w.call(15, 1, &args).await?.word()?);
        }
        Ok(())
    }
    pub fn enabled(&self) -> Vec<Point> {
        self.points
            .iter()
            .filter(|p| p.2.is_some())
            .map(|p| p.0)
            .collect()
    }
    async fn locals(&self, w: &mut Wire, frame: &[u8], loc: Location) -> Result<Vec<String>> {
        let mut vars = vec![];
        let mut d = match w.call(6, 2, &loc.ids(w.sizes)).await {
            Ok(d) => d,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(vars),
            Err(e) => return Err(e),
        };
        d.word()?;
        let mut slots = vec![];
        for _ in 0..d.count()? {
            let start = d.id(8)?;
            let name = d.text()?;
            let ty = d.text()?;
            let length = d.word()?;
            let index = d.word()?;
            if start <= loc.index
                && loc.index < start.saturating_add(length.into())
                && matches!(name.as_str(), "previous" | "line" | "gate" | "reply")
                && matches!(ty.as_str(), "I" | "Ljava/lang/String;" | "Ljava/io/File;")
            {
                slots.push((name, ty, index));
            }
        }
        if slots.is_empty() {
            return Ok(vars);
        }
        let mut args = frame.to_vec();
        args.extend((slots.len() as u32).to_be_bytes());
        for (_, ty, index) in &slots {
            args.extend(index.to_be_bytes());
            args.push(ty.as_bytes()[0]);
        }
        let mut d = w.call(16, 1, &args).await?;
        if d.count()? as usize != slots.len() {
            return Err(invalid());
        }
        for (name, ty, _) in slots {
            let value = match d.byte()? {
                b'I' => (d.word()? as i32).to_string(),
                b's' | b'L' => {
                    let id = d.id(w.sizes.object)?;
                    if id == 0 {
                        "null".into()
                    } else if ty == "Ljava/lang/String;" {
                        let mut arg = vec![];
                        put(&mut arg, id, w.sizes.object);
                        let value = w.call(10, 1, &arg).await?.text()?;
                        format!("{:?}", value.chars().take(120).collect::<String>())
                    } else {
                        format!("File@{id:x}")
                    }
                }
                _ => return Err(invalid()),
            };
            vars.push(format!("{name} = {value}"));
        }
        Ok(vars)
    }

    async fn instance(&self, w: &mut Wire, frame: &[u8]) -> Result<Vec<String>> {
        let mut d = w.call(16, 3, frame).await?;
        d.byte()?;
        let id = d.id(w.sizes.object)?;
        if id == 0 {
            return Ok(vec![]);
        }
        let mut args = vec![];
        put(&mut args, id, w.sizes.object);
        args.extend((self.fields.len() as u32).to_be_bytes());
        for (id, _) in &self.fields {
            put(&mut args, *id, w.sizes.field);
        }
        let mut d = w.call(9, 2, &args).await?;
        if d.count()? as usize != self.fields.len() {
            return Err(invalid());
        }
        self.fields
            .iter()
            .map(|(_, name)| {
                if d.byte()? != b'I' {
                    return Err(invalid());
                }
                Ok(format!("this.{name} = {}", d.word()? as i32))
            })
            .collect()
    }

    pub async fn stopped(&mut self, w: &mut Wire) -> Result<(u64, Snapshot)> {
        let s = w.sizes;
        let mut d = w.event().await?;
        if d.byte()? != 1 || d.count()? != 1 || d.byte()? != 2 {
            return Err(invalid());
        }
        let request = d.word()?;
        let thread = d.id(s.object)?;
        let loc = Location::read(&mut d, s)?;
        let hit = self
            .points
            .iter()
            .find(|(_, p, id)| {
                *id == Some(request)
                    && loc.class == self.activity
                    && p.method == loc.method
                    && p.index == loc.index
            })
            .ok_or_else(invalid)?
            .0;
        let mut args = vec![];
        put(&mut args, thread, s.object);
        let name = w.call(11, 1, &args).await?.text()?;
        let count = w.call(11, 7, &args).await?.count()?.min(32);
        args.extend(0u32.to_be_bytes());
        args.extend(count.to_be_bytes());
        let mut d = w.call(11, 6, &args).await?;
        let mut stack = vec![];
        let mut fields = vec![];
        for i in 0..d.count()? {
            let id = d.id(s.frame)?;
            let pos = Location::read(&mut d, s)?;
            if let std::collections::hash_map::Entry::Vacant(entry) = self.classes.entry(pos.class)
            {
                entry.insert(class(w, pos.class).await?);
            }
            let class = &self.classes[&pos.class];
            let method = class.methods.get(&pos.method).ok_or_else(invalid)?;
            let mut label = format!(
                "{}.{}",
                class.name.trim_start_matches("org.pulse.fixture."),
                method
            );
            let mut locals = vec![];
            if pos.class == self.activity {
                if let Some((_, line)) = lines(w, pos)
                    .await?
                    .into_iter()
                    .rev()
                    .find(|(offset, _)| *offset <= pos.index)
                {
                    label.push_str(&format!(":{line}"));
                }
                let mut frame = vec![];
                put(&mut frame, thread, s.object);
                put(&mut frame, id, s.frame);
                if i == 0 {
                    fields = self.instance(w, &frame).await?;
                }
                locals = self.locals(w, &frame, pos).await?;
            }
            stack.push(StackEntry { label, locals });
        }
        if stack.is_empty() {
            return Err(invalid());
        }
        Ok((
            thread,
            Snapshot {
                hit,
                thread: name,
                fields,
                stack,
            },
        ))
    }
}
