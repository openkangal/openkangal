// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tools > Net of Features...: which feature reads which, the whole part in
//! one picture. A click on a point selects the feature and marks what it
//! reads and what reads it.

use crate::command::{Chart, Command, Cx, Dot, Field, FieldValue, Flow, Request, SelItem, Series};
use crate::dependence_net::Net;
use crate::doc::FeatureId;
use crate::i18n::{tr, Lang};

const PICTURE: &str = "fn_picture";
const ALL: &str = "fn_all";
const READS: &str = "fn_reads";
const READ_BY: &str = "fn_read_by";
const NOTE: &str = "fn_note";

/// Above this many only what is near the chosen feature is shown.
const MOST: usize = 300;
/// How far that reaches.
const NEAR: usize = 2;

#[derive(Default)]
pub struct DependenceNet {
    ids: Vec<FeatureId>,
    names: Vec<String>,
    net: Net,
    all: bool,
    chosen: Option<FeatureId>,
    /// Only the neighbourhood of the chosen one is shown.
    cut: bool,
}

/// The things at most `steps` lines away from `from`.
fn around(reads: &[Vec<usize>], from: usize, steps: usize) -> Vec<usize> {
    let mut far = vec![usize::MAX; reads.len()];
    far[from] = 0;
    for step in 0..steps {
        for (b, of) in reads.iter().enumerate() {
            for &a in of {
                if far[a] == step && far[b] > step {
                    far[b] = step + 1;
                }
                if far[b] == step && far[a] > step {
                    far[a] = step + 1;
                }
            }
        }
    }
    (0..reads.len()).filter(|&i| far[i] <= steps).collect()
}

/// `reads` of `kept` alone, counted anew.
fn only(reads: &[Vec<usize>], kept: &[usize]) -> Vec<Vec<usize>> {
    let place = |i: &usize| kept.iter().position(|k| k == i);
    let of = |k: &usize| reads[*k].iter().filter_map(place).collect();
    kept.iter().map(of).collect()
}

impl DependenceNet {
    fn read(&mut self, cx: &Cx) {
        let features = &cx.doc.state.features;
        // The planes every part begins with and the bodies say nothing here.
        let shown: Vec<_> = (features.iter())
            .filter(|f| !f.kind.is_container() && cx.doc.plane(f.id).is_none())
            .collect();
        let mut ids: Vec<FeatureId> = shown.iter().map(|f| f.id).collect();
        let place = |id: FeatureId| ids.iter().position(|i| *i == id);
        let mut reads: Vec<Vec<usize>> = (shown.iter())
            .map(|f| cx.doc.parents(f.id).into_iter().filter_map(place).collect())
            .collect();
        self.chosen = self.chosen.filter(|c| ids.contains(c));
        self.cut = ids.len() > MOST;
        if self.cut {
            let from = self.chosen.and_then(place).unwrap_or(ids.len() - 1);
            let mut kept = around(&reads, from, NEAR);
            kept.truncate(MOST);
            reads = only(&reads, &kept);
            ids = kept.iter().map(|&k| ids[k]).collect();
        }
        self.net = Net::of(&reads, self.all);
        let name = |id: &FeatureId| {
            cx.doc
                .feature(*id)
                .map_or_else(String::new, |f| f.name.clone())
        };
        self.names = ids.iter().map(name).collect();
        self.ids = ids;
    }

    fn place(&self) -> Option<usize> {
        let chosen = self.chosen?;
        self.ids.iter().position(|i| *i == chosen)
    }

    /// The names at the other end of the lines of the chosen one.
    fn neighbours(&self, end: usize) -> String {
        let Some(at) = self.place() else {
            return String::new();
        };
        let arcs = self.net.arcs.iter().filter(|a| a[1 - end] == at);
        let names: Vec<&str> = arcs.map(|a| self.names[a[end]].as_str()).collect();
        names.join(", ")
    }

    /// The lines `takes` lets through as one series, with gaps between them.
    fn series(&self, name: &str, takes: impl Fn(&[usize; 2]) -> bool) -> Series {
        let mut points = Vec::new();
        for (arc, line) in self.net.arcs.iter().zip(&self.net.lines) {
            if takes(arc) {
                points.extend(line.iter().map(|p| [p[0], -p[1]]));
                points.push([f64::NAN; 2]);
            }
        }
        Series {
            name: name.to_owned(),
            points,
        }
    }
}

impl Command for DependenceNet {
    fn id(&self) -> &'static str {
        "feature_net"
    }

    fn prompt(&self) -> &'static str {
        "prompt_feature_net"
    }

    fn request(&self) -> Request {
        Request {
            dialog: true,
            ..Default::default()
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.chosen = cx.selected_features().next();
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = vec![
            (PICTURE, FieldValue::Chart),
            (READS, FieldValue::Text),
            (READ_BY, FieldValue::Text),
            (ALL, FieldValue::Bool(self.all)),
        ];
        if !self.net.ring.is_empty() {
            out.push((NOTE, FieldValue::Info("fn_ring")));
        } else if self.cut {
            out.push((NOTE, FieldValue::Info("fn_cut")));
        }
        out.into_iter()
            .map(|(key, value)| Field { key, value })
            .collect()
    }

    fn chart(&self, _key: &str) -> Chart {
        let at = self.place();
        let word = |key| tr(Lang::En, key);
        let mut series = vec![self.series("", |a| !a.iter().any(|p| Some(*p) == at))];
        if at.is_some() {
            series.push(self.series(word("fn_reads"), |a| Some(a[1]) == at));
            series.push(self.series(word("fn_read_by"), |a| Some(a[0]) == at));
        }
        Chart {
            series,
            ..Chart::default()
        }
    }

    fn chart_dots(&self, _key: &str) -> Vec<Dot> {
        let at = self.place();
        (self.net.at.iter().zip(&self.names).enumerate())
            .map(|(k, (p, name))| Dot {
                name: name.clone(),
                at: [p[0], -p[1]],
                series: 0,
                is_chosen: at == Some(k),
            })
            .collect()
    }

    fn pick_dot(&mut self, _key: &str, at: usize) -> Result<(), &'static str> {
        self.chosen = self.ids.get(at).copied();
        Ok(())
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        if let (ALL, FieldValue::Bool(on)) = (key, value) {
            self.all = on;
            self.read(cx);
        }
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            READS => self.neighbours(0),
            READ_BY => self.neighbours(1),
            _ => String::new(),
        }
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
        if let Some(id) = self.chosen {
            cx.selection = vec![SelItem::Feature(id)];
        }
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_net_shows_two_steps_around_one() {
        // A row of six, each reading the one before.
        let reads: Vec<Vec<usize>> = (0..6usize)
            .map(|i| i.checked_sub(1).into_iter().collect())
            .collect();
        let kept = around(&reads, 3, 2);
        assert_eq!(kept, [1, 2, 3, 4, 5]);
        assert_eq!(only(&reads, &kept)[0], Vec::<usize>::new());
        assert_eq!(only(&reads, &kept)[1], [0]);
    }
}
