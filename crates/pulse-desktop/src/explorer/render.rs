use super::*;
use pulse_dex::{JavaStyle, JavaView};
use std::{collections::VecDeque, sync::Mutex};

const LIMIT: usize = 32 * 1024 * 1024;
#[derive(Default)]
pub(super) struct Cache {
    entries: VecDeque<(usize, JavaStyle, Arc<JavaView>, usize)>,
    bytes: usize,
    revision: u64,
}
impl Cache {
    fn get(&mut self, id: usize, style: JavaStyle) -> Option<Arc<JavaView>> {
        let i = self
            .entries
            .iter()
            .position(|v| (v.0, v.1) == (id, style))?;
        let v = self.entries.remove(i)?;
        let result = v.2.clone();
        self.entries.push_back(v);
        Some(result)
    }
    fn put(&mut self, id: usize, style: JavaStyle, view: Arc<JavaView>) {
        let bytes = view.text.capacity()
            + 8 * (view.text.lines().count() + view.unsupported.capacity())
            + view
                .method_reports()
                .iter()
                .map(|r| 64 + r.signature.capacity())
                .sum::<usize>();
        if bytes > LIMIT || self.get(id, style).is_some() {
            return;
        }
        while self.bytes + bytes > LIMIT || self.entries.len() >= 128 {
            self.bytes -= self.entries.pop_front().unwrap().3;
        }
        self.bytes += bytes;
        self.entries.push_back((id, style, view, bytes));
    }
    pub(super) fn invalidate(&mut self, id: usize) {
        self.revision = self.revision.wrapping_add(1);
        self.entries.retain(|v| v.0 != id);
        self.bytes = self.entries.iter().map(|v| v.3).sum();
    }
}
#[derive(Default)]
pub(super) struct Renderer {
    pub cache: Arc<Mutex<Cache>>,
    pub(super) pending: Option<(u64, Box<Event>)>,
    serial: u64,
    ready: Option<Arc<JavaView>>,
}
fn generate(
    index: &Index,
    id: usize,
    style: JavaStyle,
    edits: &Edits,
) -> Result<Arc<JavaView>, String> {
    if let Some(text) = edits.get(&id) {
        pulse_dex::java_view_with_style(text, style)
            .map(Arc::new)
            .map_err(|e| e.to_string())
    } else {
        index
            .java(id, style)
            .map(Arc::new)
            .map_err(|e| e.to_string())
    }
}
impl Explorer {
    pub(super) fn render_java(&self, style: JavaStyle) -> Result<JavaView, String> {
        let src = self.source.as_ref().ok_or("No class")?;
        let mut view = if let (Some(idx), Some(id), Some(original)) =
            (&self.index, self.selected, &self.original)
            && (Arc::ptr_eq(original, src) || self.edits.get(&id) == Some(&src.text))
        {
            let cache = &self.renderer.cache;
            let found = self
                .renderer
                .ready
                .clone()
                .or_else(|| cache.lock().unwrap().get(id, style));
            let raw = if let Some(view) = found {
                view
            } else {
                let view = generate(idx, id, style, &self.edits)?;
                cache.lock().unwrap().put(id, style, view.clone());
                view
            };
            (*raw).clone()
        } else {
            pulse_dex::java_view_with_style(&src.text, style).map_err(|e| e.to_string())?
        };
        if self.prefs.full {
            super::appearance::expand(&mut view.text)
        }
        Ok(view)
    }
    pub(super) fn warmup(&self, id: usize) -> impl FnOnce(&Index) + Send + use<> {
        let needed = self.prefer_java
            || self.browser.split
            || self.resume.as_ref().is_some_and(|r| r.java || r.split)
            || self
                .browser
                .pending
                .as_ref()
                .is_some_and(|p| p.java || p.split)
            || self
                .work
                .tabs
                .iter()
                .any(|t| t.id == id && (t.java || t.split));
        let cache = self.renderer.cache.clone();
        let revision = cache.lock().unwrap().revision;
        let style = self.resume.as_ref().map_or(self.java_style, |r| {
            if r.conservative {
                JavaStyle::Conservative
            } else {
                JavaStyle::Readable
            }
        });
        let edits = self.edits.clone();
        move |idx| {
            if needed
                && cache.lock().unwrap().get(id, style).is_none()
                && let Ok(view) = generate(idx, id, style, &edits)
            {
                let mut cache = cache.lock().unwrap();
                if cache.revision == revision {
                    cache.put(id, style, view)
                }
            }
        }
    }
}
impl App {
    pub(crate) fn dispatch_explorer(&mut self, event: Event) -> Task<Msg> {
        let e = &mut self.explorer;
        if let Event::Rendered(epoch, serial, id, style, result) = event {
            if epoch != e.epoch
                || e.selected != Some(id)
                || e.renderer.pending.as_ref().map(|v| v.0) != Some(serial)
            {
                return Task::none();
            }
            let (_, next) = e.renderer.pending.take().unwrap();
            match result {
                Ok(view) => {
                    e.renderer
                        .cache
                        .lock()
                        .unwrap()
                        .put(id, style, view.clone());
                    e.renderer.ready = Some(view);
                    let task = self.explorer_event(*next);
                    self.explorer.renderer.ready = None;
                    return task;
                }
                Err(err) => {
                    e.tools.message = Some(err);
                    return Task::none();
                }
            }
        }
        if matches!(
            event,
            Event::Select(_)
                | Event::Toggle
                | Event::Edit(_)
                | Event::Reload
                | Event::SwitchView
                | Event::Browse(browser::Action::Split)
                | Event::Extra(extra::Action::Style(_))
        ) {
            e.renderer.pending = None;
        }
        let style = match event {
            Event::SwitchView if e.java_map().is_none() => Some(e.java_style),
            Event::Browse(browser::Action::Split) if !e.browser.split => Some(e.java_style),
            Event::Extra(extra::Action::Style(style)) if e.java_map().is_some() => Some(style),
            Event::Extra(extra::Action::CopyMethod(true) | extra::Action::Export)
                if e.java_map().is_none() =>
            {
                Some(e.java_style)
            }
            _ => None,
        };
        if let (Some(style), Some(index), Some(id), Some(_)) =
            (style, e.index.clone(), e.selected, &e.source)
            && e.editor.is_none()
            && self.running.is_none()
            && e.renderer.cache.lock().unwrap().get(id, style).is_none()
        {
            e.renderer.serial += 1;
            let serial = e.renderer.serial;
            e.renderer.pending = Some((serial, Box::new(event)));
            let epoch = e.epoch;
            let edits = e.edits.clone();
            return Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || generate(&index, id, style, &edits))
                        .await
                        .map_err(|e| e.to_string())?
                },
                move |r| Msg::Explorer(Event::Rendered(epoch, serial, id, style, r)),
            );
        }
        self.explorer_event(event)
    }
}

#[test]
fn bounded_lru_and_invalidation() {
    let mut cache = Cache::default();
    let view = Arc::new(
        pulse_dex::java_view(".class public Ltest/A;\n.super Ljava/lang/Object;\n").unwrap(),
    );
    for id in 0..128 {
        cache.put(id, JavaStyle::Readable, view.clone());
    }
    assert!(cache.get(0, JavaStyle::Readable).is_some());
    cache.put(0, JavaStyle::Conservative, view);
    assert!(cache.get(1, JavaStyle::Readable).is_none());
    cache.invalidate(0);
    assert_eq!(cache.entries.len(), 126);
    assert!(cache.get(0, JavaStyle::Conservative).is_none());
}
