//! The composer's model picker. An idle chat uses the same saved choices as Preferences.
//! A running session is authoritative, including model-dependent configuration changes.
use super::*;

type Icon = ui_kit::SearchIcon<'static>;

macro_rules! mark {
    ($name:literal, $ink:ident) => {
        &|p: &egui::Painter, rect: egui::Rect, _: egui::Color32| ui_kit::icons::paint_ink(p, rect, $name, Tokens::get().$ink)
    };
}

/// Match model family before provider. A gateway can offer several unrelated families.
/// Only the mark depends on this classification. IDs, display names and order come from the agent.
fn mark_for(text: &str) -> Option<Icon> {
    let text = compact_text(text, 128).to_ascii_lowercase();
    let mut provider: Option<Icon> = None;
    for token in text.split(|c: char| !c.is_ascii_alphanumeric()) {
        let icon: Icon = match token {
            "opus" => return Some(mark!("ai_gem", form_tab_ink)),
            "haiku" => return Some(mark!("ai_leaf", sketch_ink)),
            "sonnet" => return Some(mark!("ai_wave", selected_ink)),
            "fable" => return Some(mark!("ai_book", surface_ink)),
            "codex" => return Some(mark!("ai_terminal", selected_ink)),
            "claude" | "anthropic" => mark!("ai_rays", surface_ink),
            "gpt" | "chatgpt" | "openai" | "o1" | "o3" | "o4" => mark!("ai_aperture", sketch_ink),
            "gemini" | "google" | "antigravity" => mark!("ai_spark", selected_ink),
            "grok" | "xai" => mark!("ai_orbit", form_ink),
            "mistral" | "vibe" | "codestral" | "devstral" => mark!("ai_peaks", surface_ink),
            "copilot" => mark!("ai_goggles", form_tab_ink),
            "opencode" => mark!("ai_brackets", form_ink),
            "goose" => mark!("ai_wings", sketch_ink),
            "deepseek" => mark!("ai_sail", selected_ink),
            "meta" | "llama" | "ollama" => mark!("ai_loop", selected_ink),
            "lmstudio" | "qwen" | "qwen2" | "qwen3" => mark!("ai_nodes", form_tab_ink),
            _ => continue,
        };
        provider = Some(icon);
    }
    provider
}

fn agent_icon(agent: &agents::Entry) -> Icon {
    mark_for(&agent.name)
        .or_else(|| mark_for(&agent.id))
        .unwrap_or_else(|| if agent.kind.is_api() { mark!("ai_stack", selected_ink) } else { mark!("assistant", form_ink) })
}

fn model_icon(value: &str, label: &str, group: Option<&str>, fallback: Icon) -> Icon {
    mark_for(label).or_else(|| mark_for(value)).or_else(|| group.and_then(mark_for)).unwrap_or(fallback)
}

fn effort(option: &acp::ConfigOption) -> bool {
    matches!(option.category.as_str(), "thought_level" | "reasoning_effort")
        || matches!(option.id.as_str(), "effort" | "reasoning_effort" | "reasoning-effort")
}

fn option_icon(option: &acp::ConfigOption) -> Icon {
    if effort(option) {
        mark!("ai_effort", selected_ink)
    } else if is_service_tier_option(option) {
        mark!("ai_speed", sketch_ink)
    } else if option.id == "ultracode" {
        mark!("ai_bolt", surface_ink)
    } else {
        mark!("ai_mode", form_tab_ink)
    }
}

#[derive(Clone, Default)]
pub(super) struct OfflineChoices {
    model: String,
    name: String,
    models: Vec<acp::ModelInfo>,
    options: Vec<acp::ConfigOption>,
    tier: agents::ServiceTier,
}

impl OfflineChoices {
    pub(super) fn for_agent(app: &SolveApp, id: Option<&str>) -> Self {
        let Some(id) = id.filter(|_| !app.agent_chat.state().running()) else { return Self::default() };
        let p = &app.preferences;
        let model = p
            .agent_models
            .get(id)
            .or_else(|| app.agent_chat.picker_defaults.get(id))
            .cloned()
            .or_else(|| p.agents.iter().find(|a| a.id == id).map(|a| a.model.clone()))
            .unwrap_or_default();
        let cached = p.agent_model_cache.get(id).map_or(&[][..], Vec::as_slice);
        let name = cached.iter().find(|m| m.id == model).map_or_else(|| model.clone(), |m| m.name.clone());
        // Avoid cloning a large provider catalogue every frame when only its trigger is visible.
        let models = if app.agent_chat.picker_open {
            cached.iter().map(|m| acp::ModelInfo { id: m.id.clone(), name: m.name.clone(), description: m.description.clone() }).collect()
        } else {
            Vec::new()
        };
        Self { model, name, models, options: effective_config_options(app, id), tier: p.agent_service_tiers.get(id).copied().unwrap_or_default() }
    }
}

fn selected(option: &acp::ConfigOption) -> Option<&acp::ConfigChoice> {
    option.options.iter().find(|choice| choice.value == option.current_value)
}

fn active_option(chat: &AgentChat) -> Option<&acp::ConfigOption> {
    chat.config_options.as_ref()?.iter().find(|o| is_model_option(o))
}

fn options<'a>(chat: &'a AgentChat, view: &'a PanelView) -> &'a [acp::ConfigOption] {
    chat.config_options.as_deref().unwrap_or(&view.offline.options)
}

/// The one persistent trigger is in the message box, next to SolidCraft permissions.
pub(super) fn switcher(chat: &mut AgentChat, view: &PanelView, ui: &mut egui::Ui) {
    let t = Tokens::get();
    let agent = view.current.as_ref();
    let agent_name =
        agent.map_or_else(|| if chat.detecting.is_some() { tr!("ui.agent_chat_detecting") } else { tr!("ui.agent_chat_pick") }, |e| e.name.as_str());
    let fallback = agent.map_or(mark!("ai_stack", selected_ink) as Icon, agent_icon);
    let option = active_option(chat);
    let (id, label) = if let Some(o) = option {
        (o.current_value.as_str(), config_value(o, selected(o)))
    } else if chat.models_shown() {
        (chat.model.as_str(), chat.models.iter().find(|m| m.id == chat.model).map_or(chat.model.as_str(), |m| m.name.as_str()))
    } else {
        (view.offline.model.as_str(), view.offline.name.as_str())
    };
    let icon = model_icon(id, label, None, fallback);
    let title = if label.is_empty() || id == "default" { agent_name } else { label };
    let detail = options(chat, view).iter().find(|o| effort(o)).map_or("", |o| config_value(o, selected(o)));
    let trigger = ui_kit::model_button(ui, title, detail, icon, chat.picker_open);
    solidcraft_ui_registry::publish_target("agent_chat:switcher", trigger.rect);
    if option.is_some() || (chat.config_options.is_none() && chat.models_shown()) || !view.offline.model.is_empty() {
        solidcraft_ui_registry::publish_target("agent_chat:model", trigger.rect);
    }
    if let Some(o) = option {
        solidcraft_ui_registry::publish_target(&format!("agent_chat:config:{}", o.id), trigger.rect);
    }
    let tip = [agent_name, label, detail, tr!("ui.agent_chat_choose_model")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n");
    let trigger = trigger.backing_on_hover_text(tip);
    if trigger.clicked() {
        chat.picker_open = !chat.picker_open;
        if chat.picker_open {
            chat.picker_epoch = chat.picker_epoch.wrapping_add(1);
            if !chat.state().running() && agent.is_some_and(|e| !chat.picker_defaults.contains_key(&e.id)) && chat.config_options.is_none() {
                chat.actions.push(PanelAction::RefreshModels);
            }
        }
    }
    if !chat.picker_open {
        return;
    }
    let mut open = true;
    let width = (ui.ctx().content_rect().width() - t.space_24).clamp(t.space_24 * 5.0, t.space_24 * 19.0);
    let popup = Container::new(ui.ctx(), Surface::Popup)
        .menu(&trigger)
        .open_bool(&mut open)
        .align(egui::RectAlign::TOP_END)
        .gap(t.space_6)
        .frame(Container::menu_frame())
        .width(width)
        .close_behavior(if egui::Popup::is_any_open(ui.ctx()) {
            egui::PopupCloseBehavior::IgnoreClicks
        } else {
            egui::PopupCloseBehavior::CloseOnClickOutside
        });
    popup.show(|ui| {
        ui.set_width(width);
        // Set this before laying out the header. A popup remembers its last size,
        // so a newly arrived catalogue otherwise inherits the loading row's height.
        ui.set_max_height((ui.ctx().content_rect().height() - t.space_24 * 3.0).max(t.space_24 * 4.0));
        ui_kit::scope(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(t.space_6, t.space_6);
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(t.space_24, t.space_24), Sense::hover());
                fallback(ui.painter(), rect, t.form_ink);
                let available = (width - t.space_24 * 8.0).max(t.space_24 * 2.0);
                ui.allocate_ui_with_layout(vec2(available, t.control_height), Layout::left_to_right(Align::Center), |ui| {
                    ui.set_width(available);
                    ui.add(egui::Label::new(RichText::new(agent_name).semibold().color(t.form_ink)).truncate().selectable(false))
                        .backing_on_hover_text(agent_name);
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if popup_icon(ui, "settings", tr!("ui.ai_settings"), "dialog:list:settings") {
                        chat.actions.push(PanelAction::OpenSettings);
                        ui.close();
                    }
                    if popup_icon(ui, "plus", tr!("ui.ai_add_agent"), "dialog:list:add") {
                        chat.actions.push(PanelAction::AddAgent);
                        ui.close();
                    }
                    if popup_icon(ui, "agent_link", tr!("ui.ai_agents"), "dialog:list:agents") {
                        chat.picking = Some(chat.picking != Some(true));
                        ui.close();
                    }
                    if chat.state().running() {
                        let tone = if chat.without_design() {
                            ui_kit::AssistantTone::Warning
                        } else if chat.state() == State::Ready {
                            ui_kit::AssistantTone::Success
                        } else {
                            ui_kit::AssistantTone::Working
                        };
                        let badge = ui_kit::assistant_badge(
                            ui,
                            if chat.without_design() { tr!("ui.agent_chat_state_no_design") } else { chat.state().label() },
                            tone,
                        );
                        if chat.without_design() {
                            badge.backing_on_hover_text(chat.no_design_hint());
                        }
                    } else if chat.active_model_probe.is_some() {
                        ui_kit::assistant_tool_status(ui, ui_kit::AssistantToolState::Running);
                    } else if agent.is_some() && popup_icon(ui, "refresh", tr!("ui.agent_chat_refresh"), "agent_chat:refresh_models") {
                        chat.actions.push(PanelAction::RefreshModels);
                    }
                });
            });
            ui.separator();
            let max_height = (ui.ctx().content_rect().height() - t.space_24 * 5.0).max(t.space_24 * 4.0);

            egui::ScrollArea::vertical()
                .id_salt("model_popup_scroll")
                .max_height(max_height)
                .min_scrolled_height(max_height.min(t.space_24 * 18.0))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        if !view.agents.is_empty() {
                            ui.allocate_ui_with_layout(vec2(t.space_24 + t.space_8, 0.0), Layout::top_down(Align::Min), |ui| {
                                ui.set_width(t.space_24 + t.space_8);
                                egui::ScrollArea::vertical()
                                    .id_salt("provider_icons")
                                    .max_height(t.space_24 * 11.0)
                                    .min_scrolled_height(t.space_24 * 10.0)
                                    .auto_shrink([false, true])
                                    .show(ui, |ui| {
                                        for e in &view.agents {
                                            let active = agent.is_some_and(|a| e.id == a.id);
                                            let r = ui
                                                .add_enabled_ui(!chat.has_active_turn() && !chat.config_pending, |ui| {
                                                    ui_kit::selector_tab(ui, &e.name, agent_icon(e), active)
                                                })
                                                .inner;
                                            solidcraft_ui_registry::publish_target(&format!("agent_chat:agent:{}", e.id), r.rect);
                                            if r.clicked() && !active {
                                                chat.actions.push(PanelAction::SwitchAgent(e.id.clone()));
                                                if !chat.picker_defaults.contains_key(&e.id) {
                                                    chat.actions.push(PanelAction::RefreshModels);
                                                }
                                                chat.picker_epoch = chat.picker_epoch.wrapping_add(1);
                                            }
                                        }
                                    });
                            });
                            ui.add_space(t.space_2);
                        }
                        ui.vertical(|ui| {
                            let state = trigger.id.with((chat.picker_epoch, agent.map(|a| &a.id)));
                            model_list(chat, view, ui, fallback, state);
                        });
                    });
                    picker_settings(ui, chat, view);
                });
        });
        solidcraft_ui_registry::publish_rect("agent_chat:picker_popup", ui.min_rect());
    });
    chat.picker_open = open;
}

fn popup_icon(ui: &mut egui::Ui, icon: &str, tip: &str, handle: &str) -> bool {
    let side = Tokens::get().form_close_size;
    let (rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    solidcraft_ui_registry::publish_target(handle, rect);
    ui_kit::icon_button_at(ui, rect, icon, tip).clicked()
}

fn model_list(chat: &mut AgentChat, view: &PanelView, ui: &mut egui::Ui, fallback: Icon, state: Id) {
    let custom = chat.custom_models_accepted();
    let modern = active_option(chat);
    let filtered;
    let rows;
    let choices: Vec<ui_kit::SearchChoice<'_>>;
    let mut open_group = None;
    let current;
    let offline = !chat.state().running() && chat.config_options.is_none();
    if let Some(o) = modern {
        current = &o.current_value;
        filtered = filter_visible_config_choices(&o.options, &view.visible_models, custom);
        choices = filtered
            .iter()
            .map(|c| ui_kit::SearchChoice {
                value: &c.value,
                label: &c.name,
                tip: &c.description,
                group: c.group.as_deref(),
                icon: Some(model_icon(&c.value, &c.name, c.group.as_deref(), fallback)),
                ..Default::default()
            })
            .collect();
    } else {
        if offline {
            current = &view.offline.model;
            let cached = filter_visible_models(&view.offline.models, &view.visible_models, false);
            let labels = model_rows(&cached);
            rows = cached.into_iter().zip(labels).map(|(m, (name, group, tip))| (m, name, group, tip)).collect();
        } else {
            current = &chat.model;
            rows = if chat.config_options.is_none() { chat.grouped_models_filtered(&view.visible_models) } else { vec![] };
            open_group = chat.shown_provider_filtered(&view.visible_models);
        }
        choices = rows
            .iter()
            .map(|(m, name, group, tip)| ui_kit::SearchChoice {
                value: &m.id,
                label: name,
                tip,
                group: group.as_deref(),
                icon: Some(model_icon(&m.id, name, group.as_deref(), fallback)),
                ..Default::default()
            })
            .collect();
    }
    if choices.is_empty() && !custom && chat.models_note.is_none() {
        let label = if chat.active_model_probe.is_some() { tr!("ui.agent_chat_models_heading") } else { tr!("ui.agent_chat_choose_model") };
        ui.label(RichText::new(label).color(Tokens::get().text_dim));
        if offline
            && view.current.is_some()
            && chat.active_model_probe.is_none()
            && ui_kit::button(ui, tr!("ui.agent_chat_refresh"), ui_kit::Button::Small).clicked()
        {
            chat.actions.push(PanelAction::RefreshModels);
        }
        return;
    }
    let picked = ui
        .add_enabled_ui(!chat.config_pending, |ui| {
            ui_kit::selector_list(
                ui,
                ui_kit::SearchPicker {
                    handles: "agent_chat:model",
                    current_value: current,
                    hint: model_search_hint(custom),
                    choices: &choices,
                    custom,
                    note: chat.models_note.as_deref(),
                    open_group: open_group.as_deref(),
                    ..Default::default()
                },
                state,
            )
        })
        .inner;
    if let Some(o) = modern {
        for (name, at) in solidcraft_ui_registry::handles("agent_chat:model:") {
            if let Some(row) = name.strip_prefix("agent_chat:model:") {
                solidcraft_ui_registry::publish_handle(&format!("agent_chat:config:{}:{row}", o.id), at);
            }
        }
    }
    let action = match picked {
        Some(ui_kit::Picked::Listed(model)) if offline => view.current.as_ref().map(|e| PanelAction::SaveModel { agent: e.id.clone(), model }),
        Some(ui_kit::Picked::Listed(value))
            if let Some(o) = modern
                && o.options.iter().any(|c| c.value == value) =>
        {
            Some(PanelAction::SetConfigOption { id: o.id.clone(), value })
        }
        Some(ui_kit::Picked::Listed(m)) if chat.models.iter().any(|c| c.id == m) => Some(PanelAction::SetModel(m)),
        Some(ui_kit::Picked::Listed(m) | ui_kit::Picked::Custom(m)) => Some(PanelAction::SetCustomModel(m)),
        None => None,
    };
    if let Some(action) = action {
        chat.actions.push(action);
    }
}

fn picker_settings(ui: &mut egui::Ui, chat: &mut AgentChat, view: &PanelView) {
    let legacy = chat.config_options.is_none();
    let mode =
        if legacy && chat.state().running() && !chat.modes.is_empty() { Some(legacy_mode_config_option(&chat.modes, &chat.mode)) } else { None };
    let settings: Vec<_> = options(chat, view).iter().filter(|o| !is_model_option(o)).chain(mode.iter()).collect();
    let endpoint = view.current.as_ref().filter(|e| legacy && !e.service_tiers().is_empty());
    if settings.is_empty() && endpoint.is_none() {
        return;
    }
    ui.separator();
    let t = Tokens::get();
    let cols = if ui.available_width() >= t.space_24 * 12.0 { 2 } else { 1 };
    let mut actions = Vec::new();
    for row in settings.chunks(cols) {
        let width = (ui.available_width() - t.space_6 * (row.len() - 1) as f32) / row.len() as f32;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = t.space_6;
            for &option in row {
                let current = selected(option);
                let label = config_button_label(option, current);
                let tip = [label.as_str(), option.description.as_str(), current.map_or("", |c| c.description.as_str())]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");
                let handles = format!("agent_chat:config:{}", option.id);
                let heading = if is_service_tier_option(option) { tr!("ui.agent_chat_service_tier") } else { config_name(option) };
                let selector = ui_kit::Selector { label: heading, value: config_value(option, current), icon: option_icon(option) };
                let response = ui
                    .add_enabled_ui(!chat.config_pending && !option.options.is_empty(), |ui| {
                        selector.show(ui, &handles, width, |ui| {
                            let mut previous = None;
                            for choice in &option.options {
                                let group = choice.group.as_deref().filter(|g| !g.is_empty());
                                if let Some(g) = group
                                    && previous != group
                                {
                                    ui.label(RichText::new(compact_text(g, 32)).color(t.text_dim).size(t.font_small)).backing_on_hover_text(g);
                                }
                                previous = group;
                                let name = config_choice_name(option, choice);
                                let row = ui_kit::selector_row(ui, name, choice.value == option.current_value, None)
                                    .backing_on_hover_text(format!("{name}\n{}", choice.description));
                                solidcraft_ui_registry::publish_target(&format!("{handles}:{}", choice.value), row.rect);
                                if row.clicked() && choice.value != option.current_value {
                                    let value = choice.value.clone();
                                    let id = option.id.clone();
                                    if !chat.state().running()
                                        && chat.config_options.is_none()
                                        && let Some(e) = &view.current
                                    {
                                        actions.push(PanelAction::SaveOption { agent: e.id.clone(), id, value });
                                    } else if id == LEGACY_MODE_OPTION_ID {
                                        actions.push(PanelAction::SetMode(value));
                                    } else {
                                        actions.push(PanelAction::SetConfigOption { id, value });
                                    }
                                }
                            }
                        })
                    })
                    .inner;
                solidcraft_ui_registry::publish_target(&handles, response.rect);
                if option.category == "mode" {
                    solidcraft_ui_registry::publish_target("agent_chat:mode", response.rect);
                }
                response.backing_on_hover_text(tip);
            }
        });
    }
    if let Some(e) = endpoint {
        let current = if chat.state().running() { chat.service_tier(e) } else { view.offline.tier };
        let selector = ui_kit::Selector { label: tr!("ui.agent_chat_service_tier"), value: current.label(), icon: mark!("ai_speed", sketch_ink) };
        let response = selector.show(ui, "sc_agent_service_tier", ui.available_width(), |ui| {
            for &tier in e.service_tiers() {
                let row = ui_kit::selector_row(ui, tier.label(), tier == current, None);
                solidcraft_ui_registry::publish_target(&format!("agent_chat:service_tier:{}", tier.id()), row.rect);
                if row.clicked() && tier != current {
                    actions.push(PanelAction::SetServiceTier(tier));
                }
            }
        });
        solidcraft_ui_registry::publish_target("agent_chat:service_tier", response.rect);
        response.backing_on_hover_text(tr!("ui.agent_chat_service_tier_tip"));
    }
    chat.actions.extend(actions);
}
