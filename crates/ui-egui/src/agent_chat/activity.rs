//! Assistant activity, shared by docked and standalone conversations.
//! Only registered commands and known bridge tools get CAD artwork. The agent
//! can supply a title and arguments, never an icon name or a permission decision.

use super::{AgentChat, Item, ToolStatus, panel, summary, times};
use crate::ui_kit::{self, AssistantTone, AssistantToolState, BackingTooltipExt as _, type_face::RichTextExt as _};
use egui::{Align, Id, Layout, RichText, Sense, Ui, vec2};
use serde_json::Value;
use solidcraft_theme::Tokens;
use solidcraft_ui_text::tr_by_id;

const PREVIEW_STEPS: usize = 5;
const STRIP_ICONS: usize = 6;

pub(super) fn icon(title: &str, input: Option<&Value>) -> &'static str {
    use solidcraft_engine::doc::Operation;
    let Some(tool) = summary::tool_name(title) else { return "assistant" };
    let command = summary::command_id(tool, input).or_else(|| {
        // Some ACP adapters send the title first and the arguments later.
        if !matches!(tool, "execute" | "call_command") || input.is_some() {
            return None;
        }
        title.split_once(':')?.1.split_whitespace().next()
    });
    if let Some(spec) = command.and_then(solidcraft_engine::find_command) {
        let params = if matches!(tool, "execute" | "call_command") { input.and_then(|v| v.get("params")) } else { input };
        if spec.id == "solid.extrude"
            && params.and_then(|v| v.get("operation")).and_then(Value::as_str).and_then(Operation::parse) == Some(Operation::Cut)
        {
            return "extrude_cut";
        }
        if !spec.icon.is_empty() && !crate::icon_svg::resolve(spec.icon).placeholder {
            return spec.icon;
        }
    }
    match tool {
        "batch" => "feature_group",
        "screenshot" | "ui.screenshot" | "ui_screenshot" | "capture_views" | "ui.render" => "camera",
        "inspect_design" | "document.inspect" | "body_topology" | "find_commands" | "describe_command" | "compare_picture" => "inspect",
        "list_commands" | "documents" | "engine.commands" => "list",
        "check_parameters" | "set_parameter" => "params",
        "cross_section" => "section",
        "skill_reference" => "help",
        "preferences" => "settings",
        "run_script" => "play",
        "measure" => "measure",
        _ => "assistant",
    }
}

fn draw_icon(ui: &mut Ui, name: &str, size: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    if ui.is_rect_visible(rect) {
        crate::icons::paint_icon(ui.painter(), rect, name, 1.0);
    }
    response
}

fn count_label(count: usize) -> String {
    if count == 1 {
        tr!("ui.agent_chat_tools_count_one", count = &count.to_string())
    } else {
        tr!("ui.agent_chat_tools_count_other", count = &count.to_string())
    }
}

fn batch_label(count: usize) -> String {
    format!("{} · {}", tr!("ui.agent_tool.batch"), count_label(count))
}

fn commands<'a>(title: &str, input: Option<&'a Value>) -> Option<&'a [Value]> {
    if summary::tool_name(title)? != "batch" {
        return None;
    }
    input?.get("commands")?.as_array().filter(|steps| !steps.is_empty()).map(Vec::as_slice)
}

fn step_icon(step: &Value) -> &'static str {
    let id = step.get("command").or_else(|| step.get("id")).and_then(Value::as_str).unwrap_or_default();
    icon(id, step.get("params"))
}

/// Retain the last step (often the cut or extrusion) even in a long sketch batch.
fn steps(ui: &mut Ui, commands: &[Value], units: summary::Units<'_>, limit: usize, wrap: bool) {
    let t = Tokens::get();
    let first = if commands.len() > limit { limit - 1 } else { commands.len() };
    let last = commands.len().saturating_sub(1);
    for (idx, step) in commands.iter().take(limit).enumerate() {
        let step = if idx == first {
            let more = tr!("ui.agent_chat_ctx_more", n = &(commands.len() - limit).to_string());
            ui.label(RichText::new(more).size(t.font_small).color(t.text_dim));
            let Some(step) = commands.last() else { break };
            step
        } else {
            step
        };
        let label = summary::step_summary(step, units).unwrap_or_else(|| tr!("ui.agent_tool.execute").to_owned());
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = t.space_6;
            ui.spacing_mut().interact_size.y = t.space_16;
            let number = if idx == first { last } else { idx } + 1;
            ui.label(RichText::new(number.to_string()).size(t.font_small).color(t.text_dim));
            draw_icon(ui, step_icon(step), t.space_16);
            let text = egui::Label::new(RichText::new(&label).color(t.form_ink).size(t.font_caption)).selectable(false);
            ui.add(if wrap { text.wrap() } else { text.truncate() }).backing_on_hover_text(&label);
        });
    }
}

/// Show the actual request the gate is holding. Keep its original warning, including
/// any file or replacement details, independent of the agent's reported tool call.
pub(super) fn approval(ui: &mut Ui, title: &str, held: Option<(&str, &Value)>, units: summary::Units<'_>) {
    let t = Tokens::get();
    let (method, input) = held.map_or((title, None), |(method, params)| (method, Some(params)));
    let cmd = commands(method, input);
    let original = crate::agent_label::card_title(solidcraft_ui_text::locale(), title);
    let detail = if method == "engine.execute" { summary::summary(method, input, None, false, units) } else { None };
    let plain = input.is_some_and(|p| title == super::gate::describe(method, p));
    let label = if plain && let Some(steps) = cmd {
        batch_label(steps.len())
    } else if plain {
        detail.clone().unwrap_or(original)
    } else {
        original
    };
    ui.horizontal_top(|ui| {
        draw_icon(ui, icon(method, input), t.space_24);
        super::markdown_view::selectable(ui, egui::Label::new(RichText::new(&label).size(t.font_label).semibold()).wrap(), false);
    });
    if !plain && let Some(detail) = detail.filter(|s| *s != label) {
        ui.add(egui::Label::new(RichText::new(detail).size(t.font_caption)).wrap());
    }
    if let Some(cmd) = cmd {
        ui.spacing_mut().item_spacing.y = t.space_3;
        steps(ui, cmd, units, 6, true);
    }
}

pub(super) fn plan(ui: &mut Ui, entries: &[(String, String)], live: bool) {
    if entries.is_empty() {
        return;
    }
    let t = Tokens::get();
    let done = entries.iter().filter(|(_, state)| state == "completed").count();
    ui_kit::assistant_tool_detail(ui, |ui| {
        ui.set_min_width(ui.available_width().max(0.0));
        ui.spacing_mut().item_spacing.y = t.space_4;
        ui.spacing_mut().interact_size.y = t.space_16;
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr!("ui.agent_activity_plan")).semibold().size(t.font_label).color(t.text));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let tone = if done == entries.len() { AssistantTone::Success } else { AssistantTone::Working };
                ui_kit::assistant_badge(ui, &format!("{done} / {}", entries.len()), tone);
            });
        });
        for (text, state) in entries {
            let current = live && state == "in_progress";
            let mark = match state.as_str() {
                "completed" => AssistantToolState::Done,
                _ if current => AssistantToolState::Running,
                _ => AssistantToolState::Pending,
            };
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = t.space_8;
                ui_kit::assistant_tool_status(ui, mark);
                let text = RichText::new(text).size(t.font_caption);
                ui.add(egui::Label::new(if current { text.semibold().color(t.form_primary) } else { text.color(t.form_dim) }).wrap());
            });
        }
    });
}

/// Calls needing attention remain separate, even in a folded group.
pub(super) fn pinned(item: &Item) -> bool {
    matches!(item, Item::Tool { status: Some(ToolStatus::Failed | ToolStatus::Pending), .. })
}

struct Call<'a> {
    title: &'a str,
    kind: &'a str,
    status: Option<ToolStatus>,
    input: Option<&'a Value>,
    output: Option<&'a str>,
    reviewing: bool,
}

impl<'a> Call<'a> {
    fn of(item: &'a Item) -> Option<Self> {
        let Item::Tool { title, kind, status, input, output, .. } = item else { return None };
        Some(Self { title, kind, status: *status, input: input.as_ref(), output: output.as_deref(), reviewing: false })
    }

    fn label(&self, units: summary::Units<'_>) -> String {
        if let Some(steps) = commands(self.title, self.input) {
            return batch_label(steps.len());
        }
        if let Some(text) = summary::summary(self.title, self.input, self.output, self.status == Some(ToolStatus::Completed), units) {
            return text;
        }
        if let Some(tool) = summary::tool_name(self.title)
            && solidcraft_engine::agent_tools::MESSAGE_TOOLS.contains(&tool)
            && !self.title.contains(char::is_whitespace)
        {
            return crate::agent_label::name(tool);
        }
        let head = self.title.split_whitespace().next().unwrap_or_default();
        if crate::agent_label::is_mcp_id(head) {
            return crate::agent_label::name(head);
        }
        summary::plain_title(self.title)
    }
}

/// Newest on the right. At small widths reserve the words first and fit as many
/// complete icons as remain. Avoid reading large results for the off-screen calls.
fn strip(ui: &mut Ui, items: &[Item], units: summary::Units<'_>) -> bool {
    let t = Tokens::get();
    let size = t.space_16 + t.space_4;
    let count = ((ui.available_width() / (size + t.space_4)) as usize).min(STRIP_ICONS);
    if count == 0 {
        return false;
    }
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let mut clicked = false;
        for call in items.iter().rev().take(count).filter_map(Call::of) {
            // A batch often culminates in an operation such as a cut. Show that
            // operation on the compact strip and a preview on hover.
            let batch = commands(call.title, call.input);
            let name = match batch.and_then(|s| s.last()) {
                Some(step) if step.get("command").and_then(Value::as_str) == Some("sketch.finish") => "sketch",
                Some(step) => step_icon(step),
                None => icon(call.title, call.input),
            };
            let r = draw_icon(ui, name, size);
            let button = r.interact(Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            clicked |= button.clicked();
            button.backing_on_hover_ui(|ui| {
                ui.label(call.label(units));
                if let Some(batch) = batch {
                    steps(ui, batch, units, PREVIEW_STEPS, true);
                }
            });
        }
        clicked
    })
    .inner
}

fn group_header(ui: &mut Ui, n: usize, id: Id, open: bool, items: &[Item], units: summary::Units<'_>) -> bool {
    let t = Tokens::get();
    let failed = items.iter().filter(|item| matches!(item, Item::Tool { status: Some(ToolStatus::Failed), .. })).count();
    ui.push_id(id, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = t.space_4;
            let (rect, _) = ui.allocate_exact_size(vec2(t.control_height, t.control_height), Sense::hover());
            let tip = if open { tr!("ui.agent_chat_tools_hide") } else { tr!("ui.agent_chat_tools_show") };
            let arrow = ui_kit::disclosure_button_at(ui, rect, open, tip);
            solidcraft_ui_registry::publish_handle(&format!("agent_chat:tools:{n}"), arrow.rect.center());
            let mut toggled = arrow.clicked();
            let label = RichText::new(count_label(items.len())).semibold().color(t.text).size(t.font_caption);
            toggled |= ui
                .add(egui::Label::new(label).truncate().sense(Sense::click()).selectable(false))
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked();
            if failed > 0 {
                let count = failed.to_string();
                let text = if failed == 1 {
                    tr!("ui.agent_chat_tools_failed_one", count = &count)
                } else {
                    tr!("ui.agent_chat_tools_failed_other", count = &count)
                };
                toggled |= ui_kit::assistant_badge(ui, &text, AssistantTone::Error).interact(Sense::click()).clicked();
            }
            if !open {
                toggled |= strip(ui, items, units);
            }
            toggled
        })
        .inner
    })
    .inner
}

pub(super) fn group(ui: &mut Ui, chat: &AgentChat, range: std::ops::Range<usize>, units: summary::Units<'_>, now: f64, busy: bool) {
    let n = range.start;
    let run = &chat.items[range];
    let id = Id::unique(("agent_chat_tools", chat.evicted_items + n as u64));
    ui_kit::assistant_tool_frame(ui, false, |ui| {
        ui.spacing_mut().item_spacing.y = Tokens::get().space_2;
        let mut open = true;
        if run.len() >= 2 && run.iter().any(|item| !pinned(item)) {
            open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
            if group_header(ui, n, id, open, run, units) {
                open = !open;
                ui.data_mut(|d| d.insert_temp(id, open));
            }
        }
        // Give running commands their own full width, even if an earlier one failed.
        for (offset, item) in run.iter().enumerate() {
            let Some(mut call) = Call::of(item) else { continue };
            let preview = !open && !pinned(item);
            if preview && call.status == Some(ToolStatus::Completed) {
                continue;
            }
            let index = n + offset;
            // The matching approval immediately below already shows the proposed steps.
            // Keep the agent's original arguments accessible under Details.
            if call.status == Some(ToolStatus::InProgress)
                && let Some(Item::Approval { id, answer: None, .. }) = chat.items.get(index + 1)
                && let Some(batch) = commands(call.title, call.input)
                && chat.held.iter().any(|held| held.id == *id && commands(&held.req.method, Some(&held.req.params)) == Some(batch))
            {
                call.reviewing = true;
                call.status = Some(ToolStatus::Pending);
            }
            let slot = chat.evicted_items + index as u64;
            if card(ui, index, slot, &call, units, chat.stamp(index), now, busy, preview) {
                ui.data_mut(|d| d.insert_temp(id, true));
            }
        }
    });
}

/// Show only outcomes the server actually confirmed, including a failed step
/// outside the short preview. An input list by itself says nothing about success.
fn batch_note(call: &Call<'_>, steps: &[Value], units: summary::Units<'_>) -> Option<String> {
    let output = call.output.filter(|s| s.len() <= super::MAX_TOOL_INPUT).and_then(|s| serde_json::from_str::<Value>(s).ok());
    let mut parts = Vec::new();
    if call.input.and_then(|i| i.get("dry_run")).and_then(Value::as_bool) == Some(true) {
        parts.push(tr!("ui.agent_activity_dry_run").to_owned());
    }
    if let Some(output) = output {
        if let Some(index) = output.pointer("/failed/index").and_then(Value::as_u64).and_then(|i| usize::try_from(i).ok())
            && let Some(step) = steps.get(index).and_then(|s| summary::step_summary(s, units))
        {
            parts.push(tr!("ui.agent_activity_failure", n = &(index + 1).to_string(), step = &step));
        }
        if output.get("rolled_back").and_then(Value::as_bool) == Some(true) {
            parts.push(tr!("ui.agent_activity_rolled_back").to_owned());
        }
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// The title has its own line. Time and disclosure share the secondary line,
/// so that even the smallest panel has room for dimensions and target names.
fn card(
    ui: &mut Ui,
    n: usize,
    slot: u64,
    call: &Call<'_>,
    units: summary::Units<'_>,
    stamp: times::Stamp,
    now: f64,
    busy: bool,
    preview: bool,
) -> bool {
    let t = Tokens::get();
    let (ink, mark, state) = match call.status {
        Some(ToolStatus::Completed) => (t.form_success, AssistantToolState::Done, "ui.ai_tool_done"),
        Some(ToolStatus::Failed) => (t.error_ink(), AssistantToolState::Failed, "ui.ai_tool_failed"),
        Some(ToolStatus::InProgress) => (t.selected_ink, AssistantToolState::Running, "ui.ai_tool_running"),
        _ => (t.form_dim, AssistantToolState::Pending, "ui.ai_tool_waiting"),
    };
    let details = call.input.is_some() || call.output.is_some();
    let id = Id::unique(("sc_agent_tool", slot));
    let mut expanded = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
    let batch = commands(call.title, call.input);
    let label = call.label(units);
    let running = (busy && call.status == Some(ToolStatus::InProgress)).then(|| times::running(&stamp, now)).flatten();
    let status = running.as_deref().unwrap_or(tr_by_id(state));
    ui_kit::assistant_activity_row(ui, mark, |ui| {
        ui.set_width(ui.available_width().max(0.0));
        let head = ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(t.space_8, t.space_2);
            ui.horizontal(|ui| {
                let r = draw_icon(ui, icon(call.title, call.input), t.control_height);
                solidcraft_ui_registry::publish_rect(&format!("agent_chat:tool:{n}:icon"), r.rect);
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width().max(0.0));
                    let text = RichText::new(&label).size(t.font_label).semibold().color(t.form_ink);
                    ui.add(egui::Label::new(text).truncate().selectable(false));
                    ui.spacing_mut().interact_size.y = t.space_16;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = t.space_4;
                        ui_kit::assistant_tool_status(ui, mark);
                        ui.add(egui::Label::new(RichText::new(status).size(t.font_small).color(ink)).truncate().selectable(false));
                        if running.is_none() {
                            panel::time_label(ui, n, &stamp, now);
                        }
                        if (details || preview) && ui.available_width() >= t.space_16 {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let (rect, _) = ui.allocate_exact_size(vec2(t.space_14, t.space_14), Sense::hover());
                                ui_kit::disclosure(ui.painter(), rect.center(), !preview && expanded.is_open(), t.text_dim);
                                let title = if preview { tr!("ui.agent_chat_tools_show") } else { tr!("ui.ai_tool_details") };
                                ui.add(egui::Label::new(RichText::new(title).size(t.font_small).color(t.text_dim)).truncate().selectable(false));
                            });
                        }
                    });
                });
            });
            if let Some(cmd) = batch {
                if let Some(note) = batch_note(call, cmd, units) {
                    ui.add(egui::Label::new(RichText::new(note).size(t.font_caption).color(ink)).wrap().selectable(false));
                }
                let more = !preview && expanded.is_open();
                if more || !call.reviewing {
                    steps(ui, cmd, units, if more { 24 } else { PREVIEW_STEPS }, more);
                }
            }
        });
        let click = ui.interact(head.response.rect, id.with("head"), Sense::click());
        let clicked = click.clicked();
        click.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), format!("{label} · {status}")));
        let click = if details || preview { click.on_hover_cursor(egui::CursorIcon::PointingHand) } else { click };
        click.backing_on_hover_ui(|ui| {
            ui.label(&label);
            if !call.kind.is_empty() && call.kind != "other" {
                ui.weak(call.kind);
            }
            if call.title != label {
                ui.weak(call.title);
            }
        });
        if preview {
            return clicked;
        }
        solidcraft_ui_registry::publish_target(&format!("agent_chat:tool:{n}"), head.response.rect);
        if details && clicked {
            expanded.toggle(ui);
        }
        expanded.show_body_unindented(ui, |ui| {
            if let Some(input) = call.input {
                let text = serde_json::to_string_pretty(input).unwrap_or_default();
                let copy = tool_detail(ui, tr!("ui.ai_tool_arguments"), &text, id.with("in"));
                solidcraft_ui_registry::publish_handle(&format!("agent_chat:tool:{n}:copy:arguments"), copy.rect.center());
            }
            if let Some(o) = call.output {
                let copy = tool_detail(ui, tr!("ui.ai_tool_result"), o, id.with("out"));
                solidcraft_ui_registry::publish_handle(&format!("agent_chat:tool:{n}:copy:result"), copy.rect.center());
            }
        });
        false
    })
    .inner
}

/// Longest raw text shown under a card's Details (characters).
const MAX_DETAIL: usize = 8000;

/// One part of a card's Details: a bounded, scrolling preview and a Copy action for the full text.
fn tool_detail(ui: &mut egui::Ui, heading: &str, text: &str, id: Id) -> egui::Response {
    let t = Tokens::get();
    let copy = ui
        .horizontal(|ui| {
            ui.label(RichText::new(heading).size(t.font_small).color(t.text_dim));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui_kit::button(ui, tr!("ui.agent_chat_copy"), ui_kit::Button::Small)).inner
        })
        .inner;
    if copy.clicked() {
        ui.ctx().copy_text(text.to_owned());
    }
    let shown: String =
        if text.chars().count() > MAX_DETAIL { text.chars().take(MAX_DETAIL).chain(std::iter::once('…')).collect() } else { text.to_string() };
    ui_kit::assistant_tool_detail(ui, |ui| {
        ui.set_min_width(ui.available_width());
        egui::ScrollArea::vertical().id_salt(id).max_height(180.0).show(ui, |ui| {
            super::markdown_view::selectable(ui, egui::Label::new(RichText::new(shown).monospace().size(t.font_small)).wrap(), false);
        });
    });
    copy
}

/// One line of the actual document diff. An undone edit stays legible but
/// loses the action colour and can no longer light a feature in the model.
pub(super) fn change(ui: &mut Ui, line: &super::ChangeLine, undone: bool) -> egui::Response {
    use super::ChangeKind;
    let t = Tokens::get();
    let Some(change) = line.change else {
        return ui.label(RichText::new(&line.text).size(t.font_caption).color(t.form_dim));
    };
    let (tag, tone) = match change {
        ChangeKind::Added => (tr!("ui.agent_activity_added"), AssistantTone::Success),
        ChangeKind::Edited => (tr!("ui.agent_activity_edited"), AssistantTone::Working),
        ChangeKind::Removed => (tr!("ui.agent_activity_removed"), AssistantTone::Error),
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = t.space_6;
        ui.spacing_mut().interact_size.y = t.space_16;
        draw_icon(ui, line.icon, t.space_16 + t.space_4);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui_kit::assistant_badge(ui, tag, if undone { AssistantTone::Neutral } else { tone });
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let label = line.text.get(2..).unwrap_or(&line.text).replace(" -> ", " → ");
                let text = RichText::new(&label).size(t.font_caption);
                let text = if undone { text.strikethrough().color(t.form_dim) } else { text.color(t.form_ink) };
                ui.add(egui::Label::new(text).truncate()).backing_on_hover_text(&label);
            });
        });
    })
    .response
}
