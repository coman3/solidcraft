//! Offline product marks for the Assistant. These use the original SVG view boxes,
//! gradients and masks, independently of SolidCraft's command icon palette.
use super::{Icon, compact_text};
use egui::{Color32, Id, Painter, Rect, pos2, vec2};
use solidcraft_theme::Tokens;

macro_rules! logos {
    ($($brand:ident => $asset:literal),* $(,)?) => {
        #[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
        pub(super) enum Logo { $($brand),* }

        impl Logo {
            #[cfg(test)]
            const ALL: &[Self] = &[$(Self::$brand),*];

            fn svg(self) -> &'static str {
                match self { $(Self::$brand => include_str!(concat!("../icons/agents/", $asset, ".svg"))),* }
            }

            pub(super) fn icon(self) -> Icon {
                match self { $(Self::$brand => &|p, rect, ink| Self::$brand.paint(p, rect, ink)),* }
            }
        }
    };
}

logos! {
    AiMl => "aimlapi",
    Antigravity => "antigravity-color",
    Atlas => "atlascloud",
    Claude => "claude-color",
    Copilot => "github-copilot-cli",
    DeepSeek => "deepseek-color",
    Gemini => "gemini-color",
    Gemma => "gemma-color",
    Goose => "goose",
    Grok => "grok-build",
    Kimi => "kimi",
    LmStudio => "lmstudio",
    Meta => "meta-color",
    MiniMax => "minimax-color",
    Mistral => "mistral-color",
    Ollama => "ollama",
    OpenAi => "codex-acp",
    OpenClaw => "openclaw-color",
    OpenCode => "opencode",
    OpenRouter => "openrouter",
    Qwen => "qwen-code",
    Zai => "zai",
}

impl Logo {
    /// A model family takes precedence over a gateway prefix such as openrouter/ or ollama/.
    pub(super) fn identify(text: &str) -> Option<Self> {
        let text = compact_text(text, 128).to_ascii_lowercase();
        let mut provider = match text.as_str() {
            "lm studio" => Some(Self::LmStudio),
            "ai/ml api" => Some(Self::AiMl),
            "atlas cloud" => Some(Self::Atlas),
            "z.ai" => Some(Self::Zai),
            _ => None,
        };
        for token in text.split(|c: char| !c.is_ascii_alphanumeric()) {
            let logo = match token {
                "claude" | "opus" | "haiku" | "sonnet" | "fable" => return Some(Self::Claude),
                "codex" | "gpt" | "chatgpt" | "o1" | "o3" | "o4" => return Some(Self::OpenAi),
                "antigravity" => return Some(Self::Antigravity),
                "gemini" => return Some(Self::Gemini),
                "gemma" | "gemma2" | "gemma3" | "gemma4" => return Some(Self::Gemma),
                "grok" | "xai" => return Some(Self::Grok),
                "mistral" | "vibe" | "codestral" | "devstral" => return Some(Self::Mistral),
                "deepseek" => return Some(Self::DeepSeek),
                "llama" | "llama2" | "llama3" | "llama4" => return Some(Self::Meta),
                "qwen" | "qwen2" | "qwen3" | "qwen4" => return Some(Self::Qwen),
                "kimi" | "moonshot" => return Some(Self::Kimi),
                "minimax" => return Some(Self::MiniMax),
                "glm" | "zai" => return Some(Self::Zai),
                "anthropic" => Self::Claude,
                "openai" => Self::OpenAi,
                "google" => Self::Gemini,
                "copilot" => Self::Copilot,
                "opencode" => Self::OpenCode,
                "goose" => Self::Goose,
                "meta" => Self::Meta,
                "ollama" => Self::Ollama,
                "lmstudio" => Self::LmStudio,
                "openrouter" => Self::OpenRouter,
                "openclaw" => Self::OpenClaw,
                "aimlapi" => Self::AiMl,
                "atlascloud" => Self::Atlas,
                _ => continue,
            };
            provider = Some(logo);
        }
        provider
    }

    pub(super) fn model(value: &str, label: &str, group: Option<&str>) -> Option<Self> {
        Self::identify(label).or_else(|| Self::identify(value)).or_else(|| group.and_then(Self::identify))
    }

    fn raster(self, px: u32) -> Option<egui::ColorImage> {
        let svg = self.svg().replace("currentColor", "white");
        let tree = resvg::usvg::Tree::from_str(&svg, &Default::default()).ok()?;
        let mut pixels = tiny_skia::Pixmap::new(px, px)?;
        let scale = px as f32 / tree.size().width().max(tree.size().height());
        resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixels.as_mut());
        Some(egui::ColorImage::from_rgba_premultiplied([px as usize; 2], pixels.data()))
    }

    fn paint(self, p: &Painter, rect: Rect, ink: Color32) {
        let ppp = p.pixels_per_point();
        let px = (rect.width().min(rect.height()) * ppp).round().clamp(1.0, 128.0) as u32;
        let id = Id::unique("sc_agent_logo").with((self, px));
        let ctx = p.ctx();
        let cached = ctx.data_mut(|data| data.get_temp::<egui::TextureHandle>(id));
        let texture = match cached {
            Some(texture) => texture,
            None => {
                let Some(image) = self.raster(px) else { return };
                let texture = ctx.load_texture(format!("agent:{self:?}:{px}"), image, egui::TextureOptions::LINEAR);
                ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
                texture
            }
        };
        // Only monochrome logos inherit the label colour, including in a selected row.
        let tint = if self.svg().contains("currentColor") { ink } else { Tokens::get().file_image_tint };
        let side = px as f32 / ppp;
        let min = rect.center() - vec2(side, side) * 0.5;
        let min = pos2((min.x * ppp).round() / ppp, (min.y * ppp).round() / ppp);
        p.image(texture.id(), Rect::from_min_size(min, vec2(side, side)), Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), tint);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovered_agents_have_matching_logos_for_both_name_and_id() {
        for agent in crate::agent_chat::discover::KNOWN {
            let logo = Logo::identify(agent.id).unwrap();
            assert_eq!(Logo::identify(agent.name), Some(logo), "{}", agent.name);
        }
    }

    #[test]
    fn model_families_override_gateways_and_ignore_unrelated_names() {
        for name in ["Opus 5.6", "Sonnet 5.6", "Haiku", "Fable"] {
            assert_eq!(Logo::model("default", name, Some("Copilot")), Some(Logo::Claude));
        }
        assert_eq!(Logo::model("openrouter/openai/gpt-5", "Fast", None), Some(Logo::OpenAi));
        assert_eq!(Logo::model("ollama/llama3.2", "Local", None), Some(Logo::Meta));
        assert_eq!(Logo::model("default", "Fast", Some("LM Studio")), Some(Logo::LmStudio));
        assert_eq!(Logo::identify("metallurgy/octopus"), None);
    }

    #[test]
    fn every_logo_draws_at_menu_and_header_sizes() {
        for logo in Logo::ALL {
            for px in [16, 24] {
                let image = logo.raster(px).unwrap();
                assert!(image.pixels().iter().any(|p| p.a() > 128), "{logo:?} at {px}px");
            }
        }
    }
}
