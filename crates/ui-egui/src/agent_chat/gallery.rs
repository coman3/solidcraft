//! The thread's images in conversation order. The modal shares the transcript's
//! lazy textures. Only the active image and visible neighbours need decoding.
use super::*;

impl Gallery {
    pub(in crate::agent_chat) fn open(chat: &AgentChat, message: usize, index: usize) -> Option<Self> {
        let mut pictures = Vec::new();
        let mut selected = None;
        let mut request = "";
        for (n, item) in chat.items.iter().enumerate() {
            let images = match item {
                Item::User { pictures, text, .. } => {
                    request = text;
                    pictures
                }
                Item::Tool { id, .. } => {
                    let Some(pictures) = chat.tool_pictures.get(id) else { continue };
                    pictures
                }
                _ => continue,
            };
            if images.is_empty() {
                continue;
            }
            let caption = compact_text(request.trim(), 300).replace(['\r', '\n'], " ");
            for (i, picture) in images.iter().enumerate() {
                if (n, i) == (message, index) {
                    selected = Some(pictures.len());
                }
                pictures.push((picture.clone(), caption.clone()));
            }
        }
        // Draft images join the end only when previewing the draft.
        if message == chat.items.len() {
            for (i, file) in chat.attachments.iter().enumerate() {
                if let attach::Content::Picture { bytes, .. } = &file.content {
                    if index == i {
                        selected = Some(pictures.len());
                    }
                    let picture = Picture::shared(Arc::clone(bytes), file.name.clone(), false);
                    pictures.push((picture, compact_text(chat.input.trim(), 300).replace(['\r', '\n'], " ")));
                }
            }
        }
        let at = selected?;
        Some(Self { pictures, at, zoom: 1.0, pan: egui::Vec2::ZERO, center: at as f32 })
    }

    fn select(&mut self, at: usize) {
        if at != self.at && at < self.pictures.len() {
            self.at = at;
            self.zoom = 1.0;
            self.pan = egui::Vec2::ZERO;
        }
    }

    fn change_zoom(&mut self, zoom: f32, focus: egui::Vec2) {
        let next = zoom.clamp(1.0, 8.0);
        self.pan = focus - (focus - self.pan) * (next / self.zoom);
        self.zoom = next;
    }

    fn title(&self) -> &str {
        let image = &self.pictures[self.at].0;
        if image.note.is_empty() { tr!("ui.ai_tool_sum_screenshot") } else { image.note.as_str() }
    }

    fn alt(&self) -> String {
        let text = &self.pictures[self.at].1;
        if text.is_empty() { self.title().to_owned() } else { format!("{} · {text}", self.title()) }
    }
}

fn control(ui: &mut egui::Ui, icon: &str, label: &str, handle: &str, mirrored: bool) -> bool {
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(Tokens::get().control_height), Sense::hover());
    let clicked =
        if mirrored { ui_kit::mirrored_icon_button_at(ui, rect, icon, label) } else { ui_kit::icon_button_at(ui, rect, icon, label) }.clicked();
    solidcraft_ui_registry::publish_target(handle, rect);
    clicked
}

fn header(ui: &mut egui::Ui, g: &mut Gallery) -> bool {
    let t = Tokens::get();
    let mut close = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = t.space_4;
        let title_width = (ui.available_width() - t.space_24 * 8.0).max(0.0);
        if title_width > t.space_24 {
            ui.allocate_ui_with_layout(vec2(title_width, t.control_height), Layout::left_to_right(Align::Center), |ui| {
                ui.set_width(title_width);
                ui.add(egui::Label::new(RichText::new(g.title()).semibold().color(t.form_ink)).truncate()).backing_on_hover_text(g.title());
            });
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            close = control(ui, "close", tr!("ui.close"), "agent_chat:gallery_close", false);
            ui.separator();
            if control(ui, "fit", tr!("ui.fit"), "agent_chat:gallery_fit", false) {
                g.change_zoom(1.0, egui::Vec2::ZERO);
            }
            let plus = ui_kit::button(ui, "+", ui_kit::Button::Enabled(g.zoom < 8.0)).backing_on_hover_text(tr!("ui.zoom"));
            solidcraft_ui_registry::publish_target("agent_chat:gallery_zoom_in", plus.rect);
            ui.add_sized(
                vec2(t.space_24 * 2.0, t.control_height),
                egui::Label::new(RichText::new(format!("{:.0}%", g.zoom * 100.)).size(t.font_caption)),
            );
            let minus = ui_kit::button(ui, "−", ui_kit::Button::Enabled(g.zoom > 1.0)).backing_on_hover_text(tr!("ui.zoom"));
            solidcraft_ui_registry::publish_target("agent_chat:gallery_zoom_out", minus.rect);
            if plus.clicked() || minus.clicked() {
                g.change_zoom(g.zoom * if plus.clicked() { 1.5 } else { 1.0 / 1.5 }, egui::Vec2::ZERO);
            }
        });
    });
    close
}

fn preview(ui: &mut egui::Ui, g: &mut Gallery, size: egui::Vec2) {
    let t = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, t.control_radius, t.control_fill);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, g.alt()));
    let texture = match g.pictures[g.at].0.texture(ui.ctx()) {
        Shown::Ready(texture) => texture,
        Shown::Loading => {
            ui.put(Rect::from_center_size(rect.center(), egui::Vec2::splat(t.space_24)), egui::Spinner::new());
            return;
        }
        Shown::Failed => {
            painter.text(rect.center(), Align2::CENTER_CENTER, g.title(), egui::FontId::proportional(t.font_label), t.text_dim);
            return;
        }
    };
    if response.hovered() {
        let (wheel, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
        let focus = response.hover_pos().unwrap_or(rect.center()) - rect.center();
        if response.double_clicked() {
            g.change_zoom(if g.zoom > 1.0 { 1.0 } else { 2.0 }, focus);
        } else if wheel != 0.0 || pinch != 1.0 {
            g.change_zoom(g.zoom * (1.0 + wheel * 0.004).clamp(0.5, 2.0) * pinch, focus);
        }
    }
    let image_size = fit(texture.resolution_vec2(), rect.size() - egui::Vec2::splat(t.space_8)) * g.zoom;
    let range = ((image_size - rect.size()) * 0.5).max(egui::Vec2::ZERO);
    g.pan = (g.pan + response.drag_delta()).clamp(-range, range);
    let target = Rect::from_center_size(rect.center() + g.pan, image_size);
    painter.image(texture.id(), target, Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), t.file_image_tint);
    solidcraft_ui_registry::publish_rect("agent_chat:gallery_picture", rect.intersect(target));
    let cursor = if response.dragged() {
        egui::CursorIcon::Grabbing
    } else if g.zoom > 1.0 {
        egui::CursorIcon::Grab
    } else {
        egui::CursorIcon::ZoomIn
    };
    response.on_hover_cursor(cursor);
}

fn thumbnails(ui: &mut egui::Ui, g: &mut Gallery, height: f32) -> Option<usize> {
    let t = Tokens::get();
    let count = g.pictures.len();
    let mut pick = None;
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let button = egui::Vec2::splat(t.control_height);
    for (prev, name, tip, x) in [
        (true, "agent_chat:gallery_prev", tr!("ui.agent_chat_previous_picture"), bar.left() + button.x * 0.5),
        (false, "agent_chat:gallery_next", tr!("ui.agent_chat_next_picture"), bar.right() - button.x * 0.5),
    ] {
        let rect = Rect::from_center_size(pos2(x, bar.center().y), button);
        if ui
            .scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                ui.add_enabled_ui(count > 1, |ui| control(ui, "chevron_right", tip, name, prev)).inner
            })
            .inner
        {
            pick = Some(if prev { (g.at + count - 1) % count } else { (g.at + 1) % count });
        }
    }
    let strip = bar.shrink2(vec2(button.x + t.space_6, 0.));
    let width = (height * 1.4).min((strip.width() / 3. - t.space_8).max(t.space_24));
    let stride = width + t.space_8;
    let distance = g.at as f32 - g.center;
    if distance.abs() <= 0.005 {
        g.center = g.at as f32;
    } else {
        g.center += distance * (ui.input(|i| i.stable_dt) * 22.).clamp(0.1, 1.);
        ui.ctx().request_repaint();
    }
    let visible = (strip.width() * 0.5 / stride).ceil() as usize;
    let mid = g.center.round() as usize;
    let painter = ui.painter_at(strip);
    for i in mid.saturating_sub(visible)..=(mid + visible).min(count - 1) {
        let (picture, context) = &g.pictures[i];
        let center = strip.center() + vec2((i as f32 - g.center) * stride, 0.);
        let rect = Rect::from_center_size(center, vec2(width, height));
        let hit = rect.intersect(strip);
        if !hit.is_positive() {
            continue;
        }
        let response = ui.interact(hit, ui.scope_id().with(("gallery_thumb", i)), Sense::click());
        let active = g.at == i;
        let fill = if active {
            t.accent_soft
        } else if response.hovered() {
            t.hover
        } else {
            t.control_fill
        };
        painter.rect_filled(rect, t.control_radius, fill);
        if let Shown::Ready(texture) = picture.texture(ui.ctx()) {
            let size = fit(texture.resolution_vec2(), rect.shrink(t.space_4).size());
            painter.image(texture.id(), Rect::from_center_size(center, size), Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), t.file_image_tint);
        }
        if active || response.hovered() {
            painter.rect_stroke(
                rect,
                t.control_radius,
                Stroke::new(if active { 2. } else { 1. }, if active { t.accent } else { t.form_dim }),
                egui::StrokeKind::Inside,
            );
        }
        solidcraft_ui_registry::publish_target(&format!("agent_chat:gallery_thumb:{i}"), hit);
        let title = if picture.note.is_empty() { tr!("ui.ai_tool_sum_screenshot") } else { &picture.note };
        let label = format!("{} / {} · {title}\n{context}", i + 1, count);
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), active, &label));
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).backing_on_hover_text(label.trim()).clicked() {
            pick = Some(i);
        }
    }
    pick
}

pub(super) fn gallery_window(chat: &mut AgentChat, ctx: &egui::Context) {
    let Some(mut g) = chat.gallery.take() else { return };
    let count = g.pictures.len();
    if g.at >= count {
        return;
    }
    let key = ctx.input_mut(|i| {
        if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) {
            Some((g.at + count - 1) % count)
        } else if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) {
            Some((g.at + 1) % count)
        } else {
            None
        }
    });
    if let Some(i) = key {
        g.select(i);
    }
    let t = Tokens::get();
    let room = (ctx.content_rect().size() - egui::Vec2::splat(t.space_24 * 2.)).min(ctx.content_rect().size() * 0.90);
    let modal = Container::new(ctx, Surface::Window).modal(Id::unique("sc_agent_chat_gallery")).show(ctx, |ui| {
        ui.set_width(room.x.max(1.));
        ui.spacing_mut().item_spacing.y = t.space_8;
        let close = header(ui, &mut g);
        let strip_height = (room.y * 0.12).clamp(t.space_24, t.space_24 * 2.5);
        let height = room.y - strip_height - t.control_height - t.space_24 * 2.;
        preview(ui, &mut g, vec2(ui.available_width(), height.max(t.space_24)));
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{} / {}", g.at + 1, count)).size(t.font_caption).color(t.text_dim));
            let context = &g.pictures[g.at].1;
            let text = if context.is_empty() { g.title() } else { context };
            ui.add(egui::Label::new(RichText::new(text).size(t.font_caption)).truncate()).backing_on_hover_text(g.alt());
        });
        if let Some(i) = thumbnails(ui, &mut g, strip_height) {
            g.select(i);
            ui.ctx().request_repaint();
        }
        close
    });
    if !modal.inner && !modal.should_close() {
        chat.gallery = Some(g);
    }
}
