// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of the clash window: what to check, the results, what is known
//! of the chosen one.

use super::{ClashCommand, LAYOUTS, ORDERS, SHOWN, TYPES};
use crate::clash::{Kind, Scope, Status};
use crate::command::{more_heading, Field, FieldValue, Pick, Unit};
use crate::doc::FeatureId;

impl ClashCommand {
    pub(super) fn dialog_rows(&self) -> Vec<Field> {
        let (one, two) = self.scope.selections();
        let pick = |f: Option<FeatureId>| f.map(Pick::Feature);
        let button = |key, enabled| Field {
            key,
            value: FieldValue::Button { enabled },
        };
        let mut out = Vec::new();
        // One check needs no list.
        let checks = self.kept.len().max(self.at + 1);
        if checks > 1 {
            out.push(Field {
                key: "f_clash_checks",
                value: FieldValue::List {
                    rows: checks,
                    selected: Some(self.at),
                },
            });
        }
        out.push(Field {
            key: "f_clash_name",
            value: FieldValue::Edit,
        });
        out.push(Field {
            key: "f_clash_type",
            value: FieldValue::Choice {
                options: TYPES,
                selected: self.kind,
            },
        });
        if self.kind == 1 {
            out.push(Field {
                key: "f_clash_clearance",
                value: FieldValue::Length(self.clearance),
            });
        }
        out.push(Field {
            key: "f_clash_scope",
            value: FieldValue::Choice {
                options: Scope::KEYS,
                selected: self.scope.index(),
            },
        });
        if one {
            out.push(Field {
                key: "f_clash_selection_1",
                value: FieldValue::Slot {
                    filled: pick(self.one),
                    active: self.active == 0,
                },
            });
        }
        if two {
            out.push(Field {
                key: "f_clash_selection_2",
                value: FieldValue::Slot {
                    filled: pick(self.two),
                    active: self.active == 1,
                },
            });
        }
        if !self.rules.is_empty() {
            out.push(Field {
                key: "f_clash_rules",
                value: FieldValue::Table {
                    rows: self.rules.len(),
                    selected: self.rule,
                },
            });
        }
        out.push(button("f_clash_add_rule", true));
        if !self.rules.is_empty() {
            out.push(button("f_clash_rule_up", self.rule.is_some_and(|r| r > 0)));
            out.push(button("f_clash_drop_rule", self.rule.is_some()));
        }
        out.push(Field {
            key: "f_clash_apply",
            value: FieldValue::Button {
                enabled: self.ready(),
            },
        });
        if self.results.is_some() {
            let lines = self.lines();
            out.push(Field {
                key: "f_clash_count",
                value: FieldValue::Count(self.listed().len()),
            });
            out.push(Field {
                key: "f_clash_summary",
                value: FieldValue::Text,
            });
            if self.old {
                out.push(Field {
                    key: "f_clash_old",
                    value: FieldValue::Info(match self.stale {
                        true => "clash_stale",
                        false => "clash_old",
                    }),
                });
            }
            // A list with something left out says so, More open or not.
            if self.filtered() {
                out.push(Field {
                    key: "f_clash_filtered",
                    value: FieldValue::Info("clash_filtered"),
                });
            }
            if lines.is_empty() {
                out.push(Field {
                    key: "f_clash_result",
                    value: FieldValue::Info(match self.absent.is_whole() {
                        true => "clash_none",
                        false => "clash_none_of_checked",
                    }),
                });
            } else {
                out.push(Field {
                    key: "f_clash_results",
                    value: FieldValue::List {
                        rows: lines.len(),
                        selected: (self.chosen)
                            .and_then(|c| lines.iter().position(|l| *l == (c, self.turned))),
                    },
                });
            }
            out.extend(self.absent.field());
        }
        if let Some(k) = self.conflict() {
            out.push(Field {
                key: "f_clash_status",
                value: FieldValue::Choice {
                    options: Status::KEYS,
                    selected: k.status.index(),
                },
            });
            out.push(Field {
                key: "f_clash_comment",
                value: FieldValue::Edit,
            });
            out.push(Field {
                key: "f_clash_cut",
                value: FieldValue::Bool(self.cut),
            });
            match k.kind {
                Kind::Clash => {
                    out.push(Field {
                        key: "f_clash_depth",
                        value: FieldValue::Reading {
                            value: -k.value,
                            unit: Unit::Length,
                            approx: k.accuracy.is_some(),
                        },
                    });
                    out.push(Field {
                        key: "f_clash_volume",
                        value: FieldValue::Reading {
                            value: k.volume,
                            unit: Unit::Volume,
                            approx: k.accuracy.is_some(),
                        },
                    });
                }
                Kind::Clearance => out.push(Field {
                    key: "f_clash_distance",
                    value: FieldValue::Reading {
                        value: k.value,
                        unit: Unit::Length,
                        approx: k.accuracy.is_some(),
                    },
                }),
                Kind::Contact => {}
                Kind::Unknown => out.push(Field {
                    key: "f_clash_result",
                    value: FieldValue::Info(match k.late {
                        true => "clash_late_why",
                        false => "clash_unknown_why",
                    }),
                }),
            }
            if let Some(off) = k.accuracy {
                out.push(Field {
                    // Of a pair not decided it is how near the two are.
                    key: match k.kind {
                        Kind::Unknown => "f_clash_within",
                        _ => "f_clash_accuracy",
                    },
                    value: FieldValue::Reading {
                        value: off,
                        unit: Unit::Length,
                        approx: true,
                    },
                });
            }
        }
        out.push(more_heading());
        out.push(button("f_clash_new", true));
        out.push(button("f_clash_delete", self.at < self.kept.len()));
        out.push(Field {
            key: "f_clash_as_drawn",
            value: FieldValue::Bool(self.as_drawn),
        });
        out.push(Field {
            key: "f_clash_hidden",
            value: FieldValue::Bool(!self.without_hidden),
        });
        out.push(Field {
            key: "f_clash_allowed",
            value: FieldValue::Length(self.allowed),
        });
        out.push(Field {
            key: "f_clash_show",
            value: FieldValue::Choice {
                options: SHOWN,
                selected: self.shown,
            },
        });
        out.push(Field {
            key: "f_clash_order",
            value: FieldValue::Choice {
                options: ORDERS,
                selected: self.order,
            },
        });
        out.push(Field {
            key: "f_clash_layout",
            value: FieldValue::Choice {
                options: LAYOUTS,
                selected: self.layout,
            },
        });
        if self
            .results
            .as_ref()
            .is_some_and(|_| !self.listed().is_empty() || !self.absent.is_whole())
        {
            for key in ["f_clash_export", "f_clash_export_xml"] {
                out.push(Field {
                    key,
                    value: FieldValue::Button { enabled: true },
                });
            }
        }
        out
    }
}
