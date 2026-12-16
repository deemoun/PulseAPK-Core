use super::*;
use std::collections::HashMap;

#[derive(Debug)]
pub(crate) struct Diff {
    before: Arc<Source>,
    after: Arc<Source>,
    rows: Vec<(bool, usize)>,
    added: usize,
}

// Divide large changes at unique lines shared by both versions. Use a bounded
// LCS table for short runs, including repeated instructions and blank lines.
fn unique(s: &Source, range: Range<usize>) -> HashMap<&str, Option<usize>> {
    let mut lines = HashMap::new();
    for i in range {
        lines
            .entry(s.line(i))
            .and_modify(|n| *n = None)
            .or_insert(Some(i));
    }
    lines
}
impl Diff {
    pub(super) fn markers(&self) -> std::collections::BTreeMap<usize, u8> {
        // Project deleted lines onto the next surviving line (or EOF).
        let mut out = std::collections::BTreeMap::new();
        let mut delta = 0isize;
        for &(added, i) in &self.rows {
            let n = if added {
                i
            } else {
                i.saturating_add_signed(delta)
            };
            let n = n.min(self.after.rows.len().saturating_sub(1));
            *out.entry(n).or_default() |= if added { 1 } else { 2 };
            delta += if added { 1 } else { -1 };
        }
        out
    }
    pub(super) fn new(before: Arc<Source>, after: Arc<Source>) -> Self {
        let mut d = Self {
            before,
            after,
            rows: vec![],
            added: 0,
        };
        d.compare(0..d.before.rows.len(), 0..d.after.rows.len(), 0);
        d.added = d.rows.iter().filter(|(add, _)| *add).count();
        d
    }
    fn compare(&mut self, mut a: Range<usize>, mut b: Range<usize>, depth: u8) {
        while !a.is_empty()
            && !b.is_empty()
            && self.before.line(a.start) == self.after.line(b.start)
        {
            a.start += 1;
            b.start += 1
        }
        while !a.is_empty()
            && !b.is_empty()
            && self.before.line(a.end - 1) == self.after.line(b.end - 1)
        {
            a.end -= 1;
            b.end -= 1
        }
        if !a.is_empty() && !b.is_empty() {
            if a.len().saturating_mul(b.len()) <= 100_000 {
                self.small(a, b);
                return;
            }
            if depth < 8 {
                let left = unique(&self.before, a.clone());
                let right = unique(&self.after, b.clone());
                let mut anchors: Vec<(usize, usize)> = vec![];
                let mut links = vec![];
                for i in a.clone() {
                    let line = self.before.line(i);
                    if left[line].is_none() {
                        continue;
                    }
                    let Some(&Some(j)) = right.get(line) else {
                        continue;
                    };
                    let k = anchors.partition_point(|&(n, _)| n < j);
                    let prev = k.checked_sub(1).map(|n| anchors[n].1);
                    let next = (j, links.len());
                    links.push((i, j, prev));
                    if k == anchors.len() {
                        anchors.push(next)
                    } else {
                        anchors[k] = next
                    }
                }
                if let Some(&(_, last)) = anchors.last() {
                    let mut chain = vec![];
                    let mut pos = Some(last);
                    while let Some(n) = pos {
                        let (i, j, prev) = links[n];
                        chain.push((i, j));
                        pos = prev;
                    }
                    for (i, j) in chain.into_iter().rev() {
                        self.compare(a.start..i, b.start..j, depth + 1);
                        a.start = i + 1;
                        b.start = j + 1;
                    }
                    self.compare(a, b, depth + 1);
                    return;
                }
            }
        }
        self.rows.extend(a.map(|i| (false, i)));
        self.rows.extend(b.map(|i| (true, i)));
    }
    fn small(&mut self, a: Range<usize>, b: Range<usize>) {
        let (m, n) = (a.len(), b.len());
        let stride = n + 1;
        let mut dp = vec![0u32; (m + 1) * stride];
        for i in (0..m).rev() {
            for j in (0..n).rev() {
                let p = i * stride + j;
                dp[p] = if self.before.line(a.start + i) == self.after.line(b.start + j) {
                    dp[p + stride + 1] + 1
                } else {
                    dp[p + 1].max(dp[p + stride])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < m || j < n {
            let p = i * stride + j;
            if i < m && j < n && self.before.line(a.start + i) == self.after.line(b.start + j) {
                i += 1;
                j += 1;
            } else if i < m && (j == n || dp[p + stride] >= dp[p + 1]) {
                self.rows.push((false, a.start + i));
                i += 1;
            } else {
                self.rows.push((true, b.start + j));
                j += 1;
            }
        }
    }
    pub(in crate::explorer) fn view<'a>(&'a self, app: &'a App, page: usize) -> Element<'a, Msg> {
        const N: usize = 80;
        let start = page * N;
        let pages = self.rows.len().div_ceil(N).max(1);
        let mut list = iced::widget::column![].spacing(2);
        if self.rows.is_empty() {
            list = list.push(text(app.tr("NoLocalChanges")))
        }
        for &(add, n) in self.rows.iter().skip(start).take(N) {
            let src = if add { &self.after } else { &self.before };
            let line = src.line(n);
            let value = format!("{:>6}  {}  {}", n + 1, if add { "+" } else { "−" }, line);
            list = list.push(
                container(text(value).font(design::CODE).size(14))
                    .padding(4)
                    .width(Fill)
                    .style(move |t: &Theme| {
                        let c = if add {
                            t.palette().success
                        } else {
                            t.palette().danger
                        };
                        container::Style::default().background(c.scale_alpha(0.16))
                    }),
            );
        }
        iced::widget::column![
            iced::widget::row![
                text(format!(
                    "{}   +{}   −{}",
                    app.tr("LocalDiff"),
                    self.added,
                    self.rows.len() - self.added
                ))
                .font(MEDIUM)
                .width(Fill),
                button("‹").on_press_maybe(page.checked_sub(1).map(|n| msg(Action::Page(n)))),
                text(format!("{} / {}", page + 1, pages)),
                button("›")
                    .on_press_maybe((page + 1 < pages).then_some(msg(Action::Page(page + 1)))),
                button("×").style(button::text).on_press(msg(Action::Diff))
            ]
            .align_y(iced::Center)
            .spacing(8),
            scrollable(list).height(Fill).id("local-changes")
        ]
        .height(Fill)
        .spacing(6)
        .into()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn compare(before: &str, after: &str) -> Diff {
        Diff::new(
            Arc::new(Source::new(before.to_owned()).unwrap()),
            Arc::new(Source::new(after.into()).unwrap()),
        )
    }
    #[test]
    fn insert_delete_and_replace() {
        assert_eq!(
            compare("a\nb\nc\nd", "a\nx\nc\ny\nd")
                .markers()
                .into_iter()
                .collect::<Vec<_>>(),
            vec![(1, 3), (3, 1)]
        );
        assert_eq!(compare("a\nb", "a").markers().get(&0), Some(&2));
        assert_eq!(
            compare("a\nb\nc\nd", "a\nx\nc\ny\nd").rows,
            vec![(false, 1), (true, 1), (true, 3)]
        );
        assert_eq!(compare("a\nb", "b").rows, vec![(false, 0)]);
        assert!(compare("a\r\nb", "a\nb").rows.is_empty());
        assert_eq!(compare("", "test").added, 1);
    }
    #[test]
    fn large_class_has_only_two_changed_lines() {
        let text = (0..100_000)
            .map(|n| format!("row {n}\n"))
            .collect::<String>();
        let d = compare(
            &text,
            &text
                .replace("row 1\n", "edited\n")
                .replace("row 92700\n", "new\n"),
        );
        assert_eq!(
            d.rows,
            vec![(false, 1), (true, 1), (false, 92700), (true, 92700)]
        );
    }
}
