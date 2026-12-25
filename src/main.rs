#![windows_subsystem = "windows"]

mod tts;
mod voices;

use eframe::egui;
use hound::WavReader;
use rodio::{Decoder, OutputStream, Sink};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tts::{espeak_runtime_available, run_render_job, RenderEvent, RenderJob};
use voices::{Language, VOICES};

const WINDOW_TITLE: &str = "Hakuen Studio";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Studio,
    Voices,
    Prosody,
    Output,
    Player,
    Engine,
    Appearance,
}

impl Tab {
    const GROUP_MAIN: [Tab; 5] = [
        Tab::Studio,
        Tab::Voices,
        Tab::Prosody,
        Tab::Output,
        Tab::Player,
    ];
    const GROUP_SYSTEM: [Tab; 2] = [Tab::Engine, Tab::Appearance];

    fn id(self) -> u8 {
        match self {
            Tab::Studio => 0,
            Tab::Voices => 1,
            Tab::Prosody => 2,
            Tab::Output => 3,
            Tab::Player => 4,
            Tab::Engine => 5,
            Tab::Appearance => 6,
        }
    }

    fn title(self) -> &'static str {
        match self {
            Tab::Studio => "Studio",
            Tab::Voices => "Voices",
            Tab::Prosody => "Prosody",
            Tab::Output => "Output",
            Tab::Player => "Player",
            Tab::Engine => "Engine",
            Tab::Appearance => "Appearance",
        }
    }

    fn icon_bg(self) -> egui::Color32 {
        match self {
            Tab::Studio => egui::Color32::from_rgb(46, 134, 255),
            Tab::Voices => egui::Color32::from_rgb(94, 92, 230),
            Tab::Prosody => egui::Color32::from_rgb(255, 149, 0),
            Tab::Output => egui::Color32::from_rgb(48, 209, 88),
            Tab::Player => egui::Color32::from_rgb(255, 55, 95),
            Tab::Engine => egui::Color32::from_rgb(112, 118, 130),
            Tab::Appearance => egui::Color32::from_rgb(176, 62, 184),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ThemeMode {
    Auto,
    Light,
    Dark,
    Midnight,
}

impl ThemeMode {
    const ALL: [ThemeMode; 4] = [
        ThemeMode::Auto,
        ThemeMode::Light,
        ThemeMode::Dark,
        ThemeMode::Midnight,
    ];

    fn id(self) -> usize {
        match self {
            ThemeMode::Auto => 0,
            ThemeMode::Light => 1,
            ThemeMode::Dark => 2,
            ThemeMode::Midnight => 3,
        }
    }

    fn from_id(id: usize) -> Self {
        match id {
            0 => ThemeMode::Auto,
            1 => ThemeMode::Light,
            3 => ThemeMode::Midnight,
            _ => ThemeMode::Dark,
        }
    }

    fn label(self) -> &'static str {
        match self {
            ThemeMode::Auto => "Auto",
            ThemeMode::Light => "Light",
            ThemeMode::Dark => "Dark",
            ThemeMode::Midnight => "Midnight",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SurfaceStyle {
    Standard,
    Tinted,
}

impl SurfaceStyle {
    fn id(self) -> usize {
        match self {
            SurfaceStyle::Standard => 0,
            SurfaceStyle::Tinted => 1,
        }
    }

    fn from_id(id: usize) -> Self {
        if id == 1 {
            SurfaceStyle::Tinted
        } else {
            SurfaceStyle::Standard
        }
    }

    fn label(self) -> &'static str {
        match self {
            SurfaceStyle::Standard => "Standard",
            SurfaceStyle::Tinted => "Tinted",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum IconStyle {
    Colorful,
    Accent,
    Mono,
}

impl IconStyle {
    const ALL: [IconStyle; 3] = [IconStyle::Colorful, IconStyle::Accent, IconStyle::Mono];

    fn id(self) -> usize {
        match self {
            IconStyle::Colorful => 0,
            IconStyle::Accent => 1,
            IconStyle::Mono => 2,
        }
    }

    fn from_id(id: usize) -> Self {
        match id {
            1 => IconStyle::Accent,
            2 => IconStyle::Mono,
            _ => IconStyle::Colorful,
        }
    }

    fn label(self) -> &'static str {
        match self {
            IconStyle::Colorful => "Colorful",
            IconStyle::Accent => "Accent",
            IconStyle::Mono => "Mono",
        }
    }
}

struct ColorOption {
    name: &'static str,
    color: egui::Color32,
}

const ACCENTS: [ColorOption; 8] = [
    ColorOption {
        name: "Blue",
        color: egui::Color32::from_rgb(10, 132, 255),
    },
    ColorOption {
        name: "Purple",
        color: egui::Color32::from_rgb(176, 62, 184),
    },
    ColorOption {
        name: "Pink",
        color: egui::Color32::from_rgb(236, 72, 153),
    },
    ColorOption {
        name: "Red",
        color: egui::Color32::from_rgb(255, 69, 58),
    },
    ColorOption {
        name: "Orange",
        color: egui::Color32::from_rgb(255, 149, 0),
    },
    ColorOption {
        name: "Yellow",
        color: egui::Color32::from_rgb(245, 194, 17),
    },
    ColorOption {
        name: "Green",
        color: egui::Color32::from_rgb(48, 209, 88),
    },
    ColorOption {
        name: "Graphite",
        color: egui::Color32::from_rgb(138, 138, 144),
    },
];

struct HighlightOption {
    name: &'static str,
    color: Option<egui::Color32>,
}

const HIGHLIGHTS: [HighlightOption; 6] = [
    HighlightOption {
        name: "Automatic",
        color: None,
    },
    HighlightOption {
        name: "Blue",
        color: Some(egui::Color32::from_rgb(10, 132, 255)),
    },
    HighlightOption {
        name: "Purple",
        color: Some(egui::Color32::from_rgb(176, 62, 184)),
    },
    HighlightOption {
        name: "Pink",
        color: Some(egui::Color32::from_rgb(236, 72, 153)),
    },
    HighlightOption {
        name: "Orange",
        color: Some(egui::Color32::from_rgb(255, 149, 0)),
    },
    HighlightOption {
        name: "Green",
        color: Some(egui::Color32::from_rgb(48, 209, 88)),
    },
];

#[derive(Clone, Copy)]
struct Palette {
    is_dark: bool,
    bg_window: egui::Color32,
    bg_sidebar: egui::Color32,
    bg_card: egui::Color32,
    bg_control: egui::Color32,
    bg_control_hover: egui::Color32,
    bg_hover: egui::Color32,
    divider: egui::Color32,
    text_primary: egui::Color32,
    text_muted: egui::Color32,
    accent: egui::Color32,
    highlight: egui::Color32,
}

impl Palette {
    fn new(
        mode: ThemeMode,
        system_dark: bool,
        surface: SurfaceStyle,
        accent: egui::Color32,
        highlight_override: Option<egui::Color32>,
    ) -> Self {
        let resolved = match mode {
            ThemeMode::Auto => {
                if system_dark {
                    ThemeMode::Dark
                } else {
                    ThemeMode::Light
                }
            }
            other => other,
        };
        let mut p = match resolved {
            ThemeMode::Light => Self {
                is_dark: false,
                bg_window: egui::Color32::from_rgb(245, 246, 248),
                bg_sidebar: egui::Color32::from_rgb(235, 237, 241),
                bg_card: egui::Color32::from_rgb(255, 255, 255),
                bg_control: egui::Color32::from_rgb(240, 241, 245),
                bg_control_hover: egui::Color32::from_rgb(228, 230, 236),
                bg_hover: egui::Color32::from_rgb(224, 226, 233),
                divider: egui::Color32::from_rgb(214, 217, 224),
                text_primary: egui::Color32::from_rgb(24, 25, 29),
                text_muted: egui::Color32::from_rgb(98, 102, 112),
                accent,
                highlight: highlight_override.unwrap_or(accent),
            },
            ThemeMode::Midnight => Self {
                is_dark: true,
                bg_window: egui::Color32::from_rgb(16, 17, 22),
                bg_sidebar: egui::Color32::from_rgb(12, 13, 17),
                bg_card: egui::Color32::from_rgb(23, 25, 33),
                bg_control: egui::Color32::from_rgb(33, 36, 46),
                bg_control_hover: egui::Color32::from_rgb(43, 47, 60),
                bg_hover: egui::Color32::from_rgb(29, 32, 42),
                divider: egui::Color32::from_rgb(44, 48, 62),
                text_primary: egui::Color32::from_rgb(236, 239, 248),
                text_muted: egui::Color32::from_rgb(142, 150, 172),
                accent,
                highlight: highlight_override.unwrap_or(accent),
            },
            _ => Self {
                is_dark: true,
                bg_window: egui::Color32::from_rgb(28, 28, 31),
                bg_sidebar: egui::Color32::from_rgb(22, 22, 25),
                bg_card: egui::Color32::from_rgb(36, 36, 40),
                bg_control: egui::Color32::from_rgb(48, 48, 54),
                bg_control_hover: egui::Color32::from_rgb(60, 60, 68),
                bg_hover: egui::Color32::from_rgb(41, 41, 47),
                divider: egui::Color32::from_rgb(56, 56, 64),
                text_primary: egui::Color32::from_rgb(238, 239, 244),
                text_muted: egui::Color32::from_rgb(152, 154, 164),
                accent,
                highlight: highlight_override.unwrap_or(accent),
            },
        };

        if surface == SurfaceStyle::Tinted {
            let amt_win = if p.is_dark { 0.05 } else { 0.04 };
            let amt_side = if p.is_dark { 0.08 } else { 0.07 };
            let amt_card = if p.is_dark { 0.09 } else { 0.06 };
            p.bg_window = blend_color(p.bg_window, accent, amt_win);
            p.bg_sidebar = blend_color(p.bg_sidebar, accent, amt_side);
            p.bg_card = blend_color(p.bg_card, accent, amt_card);
            p.bg_control = blend_color(p.bg_control, accent, amt_card);
            p.bg_control_hover = blend_color(p.bg_control_hover, accent, amt_card);
            p.bg_hover = blend_color(p.bg_hover, accent, amt_card);
            p.divider = blend_color(p.divider, accent, 0.14);
        }
        p
    }
}

struct OutputHistoryItem {
    path: String,
    voice_label: String,
    duration_sec: f32,
}

#[derive(Clone, Copy)]
struct WavMeta {
    duration_sec: f32,
    sample_rate: u32,
    channels: u16,
    size_bytes: u64,
}

struct KokoroApp {
    model_path: String,
    voices_path: String,
    output_dir: String,
    output_name: String,
    text: String,
    selected_voice_idx: usize,
    voice_language: Language,
    speed: f32,
    pause_ms: u32,
    is_rendering: bool,
    progress: f32,
    status_detail: String,
    last_output: Option<String>,
    rename_buffer: String,
    history: Vec<OutputHistoryItem>,
    rx: Option<Receiver<RenderEvent>>,
    _audio_stream: Option<OutputStream>,
    sink: Option<Sink>,
    volume: f32,
    last_nonzero_volume: f32,
    active_audio_path: Option<String>,
    play_duration_sec: f32,
    play_accum_sec: f32,
    play_started: Option<Instant>,
    local_wavs: Vec<String>,
    wav_meta: HashMap<String, WavMeta>,
    wav_scan_at: Instant,
    active_tab: Tab,
    transition_tab: Tab,
    tab_transition_started: Option<Instant>,
    nav_history: Vec<Tab>,
    nav_index: usize,
    search_query: String,
    theme_mode: ThemeMode,
    surface_style: SurfaceStyle,
    icon_style: IconStyle,
    accent_idx: usize,
    highlight_idx: usize,
    editor_mono: bool,
    editor_font_size: f32,
    espeak_status: String,
    espeak_checked_once: bool,
    system_dark: Option<bool>,
    applied_theme_sig: Option<(usize, usize, usize, usize, usize, bool)>,
    app_icon_tex: Option<egui::TextureHandle>,
    taskbar_icon_set: bool,
    blur_resources: Arc<Mutex<Option<BlurResources>>>,
}

impl Default for KokoroApp {
    fn default() -> Self {
        let (stream, handle) = OutputStream::try_default().ok().unzip();
        let sink = handle.and_then(|h| Sink::try_new(&h).ok());
        let default_voice = VOICES
            .iter()
            .position(|voice| voice.id == "af_heart")
            .unwrap_or(0);
        let mut app = Self {
            model_path: "kokoro-v1.0.onnx".to_string(),
            voices_path: "voices-v1.0.bin".to_string(),
            output_dir: default_output_dir(),
            output_name: "narasi_fyi".to_string(),
            text: "When you press Shift plus Delete, your computer tells you that the file is gone forever. In reality, none of that data was actually deleted.".to_string(),
            selected_voice_idx: default_voice,
            voice_language: Language::All,
            speed: 1.0,
            pause_ms: 250,
            is_rendering: false,
            progress: 0.0,
            status_detail: "Siap.".to_string(),
            last_output: None,
            rename_buffer: String::new(),
            history: Vec::new(),
            rx: None,
            _audio_stream: stream,
            sink,
            volume: 1.0,
            last_nonzero_volume: 1.0,
            active_audio_path: None,
            play_duration_sec: 0.0,
            play_accum_sec: 0.0,
            play_started: None,
            local_wavs: Vec::new(),
            wav_meta: HashMap::new(),
            wav_scan_at: Instant::now() - Duration::from_secs(5),
            active_tab: Tab::Studio,
            transition_tab: Tab::Studio,
            tab_transition_started: None,
            nav_history: vec![Tab::Studio],
            nav_index: 0,
            search_query: String::new(),
            theme_mode: ThemeMode::Dark,
            surface_style: SurfaceStyle::Standard,
            icon_style: IconStyle::Colorful,
            accent_idx: 0,
            highlight_idx: 0,
            editor_mono: true,
            editor_font_size: 13.5,
            espeak_status: "Belum diperiksa".to_string(),
            espeak_checked_once: false,
            system_dark: None,
            applied_theme_sig: None,
            app_icon_tex: None,
            taskbar_icon_set: false,
            blur_resources: Arc::new(Mutex::new(None)),
        };
        app.load_settings();
        app
    }
}

impl KokoroApp {
    fn new(cc: &eframe::CreationContext<'_>, icon: Option<&egui::IconData>) -> Self {
        let mut app = Self::default();
        #[cfg(windows)]
        {
            let cjk_font_path = Path::new(r"C:\Windows\Fonts\msyh.ttc");
            if let Ok(bytes) = fs::read(cjk_font_path) {
                let mut fonts = egui::FontDefinitions::default();
                fonts.font_data.insert(
                    "hakuen_cjk".to_owned(),
                    egui::FontData::from_owned(bytes).into(),
                );
                fonts
                    .families
                    .entry(egui::FontFamily::Proportional)
                    .or_default()
                    .insert(0, "hakuen_cjk".to_owned());
                fonts
                    .families
                    .entry(egui::FontFamily::Monospace)
                    .or_default()
                    .insert(0, "hakuen_cjk".to_owned());
                cc.egui_ctx.set_fonts(fonts);
            }
        }
        if let Some(icon_data) = icon {
            let size = [icon_data.width as usize, icon_data.height as usize];
            let image = egui::ColorImage::from_rgba_unmultiplied(size, &icon_data.rgba);
            app.app_icon_tex = Some(cc.egui_ctx.load_texture(
                "app_icon",
                image,
                egui::TextureOptions::LINEAR,
            ));
        }
        app
    }

    fn settings_path() -> PathBuf {
        let base = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("hakuen_settings.cfg")
    }

    fn legacy_settings_path() -> PathBuf {
        let base = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("kokoro_settings.cfg")
    }

    fn save_settings(&self) {
        let content = format!(
            "theme_mode={}\nsurface_style={}\nicon_style={}\naccent_idx={}\nhighlight_idx={}\neditor_mono={}\neditor_font_size={:.1}\nspeed={:.2}\npause_ms={}\nvoice_id={}\noutput_dir={}\noutput_name={}\nmodel_path={}\nvoices_path={}\nvolume={:.2}\n",
            self.theme_mode.id(),
            self.surface_style.id(),
            self.icon_style.id(),
            self.accent_idx,
            self.highlight_idx,
            if self.editor_mono { 1 } else { 0 },
            self.editor_font_size,
            self.speed,
            self.pause_ms,
            VOICES[self.selected_voice_idx].id,
            self.output_dir,
            self.output_name,
            self.model_path,
            self.voices_path,
            self.volume,
        );
        let _ = fs::write(Self::settings_path(), content);
    }

    fn load_settings(&mut self) {
        let settings_path = Self::settings_path();
        let legacy_path = Self::legacy_settings_path();
        let (raw, migrate_legacy) = match fs::read_to_string(&settings_path) {
            Ok(raw) => (raw, false),
            Err(_) => match fs::read_to_string(&legacy_path) {
                Ok(raw) => (raw, true),
                Err(_) => return,
            },
        };
        for line in raw.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            match k.trim() {
                "theme_mode" => {
                    if let Ok(id) = v.trim().parse::<usize>() {
                        self.theme_mode = ThemeMode::from_id(id);
                    }
                }
                "surface_style" => {
                    if let Ok(id) = v.trim().parse::<usize>() {
                        self.surface_style = SurfaceStyle::from_id(id);
                    }
                }
                "icon_style" => {
                    if let Ok(id) = v.trim().parse::<usize>() {
                        self.icon_style = IconStyle::from_id(id);
                    }
                }
                "accent_idx" => {
                    if let Ok(i) = v.trim().parse::<usize>() {
                        self.accent_idx = i.min(ACCENTS.len() - 1);
                    }
                }
                "highlight_idx" => {
                    if let Ok(i) = v.trim().parse::<usize>() {
                        self.highlight_idx = i.min(HIGHLIGHTS.len() - 1);
                    }
                }
                "editor_mono" => {
                    self.editor_mono = v.trim() != "0";
                }
                "editor_font_size" => {
                    if let Ok(f) = v.trim().parse::<f32>() {
                        self.editor_font_size = f.clamp(11.0, 20.0);
                    }
                }
                "speed" => {
                    if let Ok(f) = v.trim().parse::<f32>() {
                        self.speed = f.clamp(0.7, 1.4);
                    }
                }
                "pause_ms" => {
                    if let Ok(n) = v.trim().parse::<u32>() {
                        self.pause_ms = n.min(1000);
                    }
                }
                "voice_id" => {
                    if let Some(pos) = VOICES.iter().position(|vc| vc.id == v.trim()) {
                        self.selected_voice_idx = pos;
                    }
                }
                "output_dir" if !v.trim().is_empty() => {
                    self.output_dir = if v.trim() == "." {
                        default_output_dir()
                    } else {
                        v.trim().to_string()
                    };
                }
                "output_name" if !v.trim().is_empty() => {
                    self.output_name = v.trim().to_string();
                }
                "model_path" if !v.trim().is_empty() => {
                    self.model_path = v.trim().to_string();
                }
                "voices_path" if !v.trim().is_empty() => {
                    self.voices_path = v.trim().to_string();
                }
                "volume" => {
                    if let Ok(f) = v.trim().parse::<f32>() {
                        self.volume = f.clamp(0.0, 1.5);
                        if self.volume > 0.001 {
                            self.last_nonzero_volume = self.volume;
                        }
                    }
                }
                _ => {}
            }
        }
        if migrate_legacy {
            let _ = fs::rename(legacy_path, settings_path);
        }
    }

    fn palette(&self) -> Palette {
        Palette::new(
            self.theme_mode,
            self.system_dark.unwrap_or(true),
            self.surface_style,
            ACCENTS[self.accent_idx].color,
            HIGHLIGHTS[self.highlight_idx].color,
        )
    }

    fn navigate(&mut self, tab: Tab) {
        if self.active_tab == tab {
            return;
        }
        self.active_tab = tab;
        self.nav_history.truncate(self.nav_index + 1);
        self.nav_history.push(tab);
        self.nav_index = self.nav_history.len() - 1;
    }

    fn go_back(&mut self) {
        if self.nav_index > 0 {
            self.nav_index -= 1;
            self.active_tab = self.nav_history[self.nav_index];
        }
    }

    fn go_forward(&mut self) {
        if self.nav_index + 1 < self.nav_history.len() {
            self.nav_index += 1;
            self.active_tab = self.nav_history[self.nav_index];
        }
    }

    fn apply_theme(ctx: &egui::Context, p: Palette) {
        ctx.options_mut(|o| {
            o.tessellation_options.feathering = true;
            o.tessellation_options.feathering_size_in_pixels = 1.0;
            o.tessellation_options.bezier_tolerance = 0.05;
        });

        let mut style = (*ctx.style()).clone();
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        style.spacing.slider_width = 160.0;
        style.spacing.slider_rail_height = 2.0;

        let mut visuals = if p.is_dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        visuals.panel_fill = p.bg_window;
        visuals.window_fill = p.bg_card;
        visuals.extreme_bg_color = p.bg_control;
        visuals.window_rounding = egui::Rounding::same(8.0);
        visuals.menu_rounding = egui::Rounding::same(6.0);
        visuals.override_text_color = Some(p.text_primary);
        visuals.slider_trailing_fill = true;
        visuals.handle_shape = egui::style::HandleShape::Rect { aspect_ratio: 1.5 };

        visuals.widgets.noninteractive.bg_fill = p.bg_card;
        visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, p.divider);
        visuals.widgets.noninteractive.rounding = egui::Rounding::same(6.0);
        visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, p.text_primary);

        visuals.widgets.inactive.bg_fill = p.bg_control;
        visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, p.divider);
        visuals.widgets.inactive.rounding = egui::Rounding::same(6.0);
        visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, p.text_primary);

        visuals.widgets.hovered.bg_fill = p.bg_control_hover;
        visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, p.accent);
        visuals.widgets.hovered.rounding = egui::Rounding::same(6.0);
        visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, p.text_primary);

        visuals.widgets.active.bg_fill = p.accent;
        visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, p.accent);
        visuals.widgets.active.rounding = egui::Rounding::same(6.0);
        visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, egui::Color32::WHITE);

        visuals.widgets.open.bg_fill = p.bg_control_hover;
        visuals.widgets.open.bg_stroke = egui::Stroke::new(1.0_f32, p.accent);
        visuals.widgets.open.rounding = egui::Rounding::same(6.0);

        let hl_alpha = if p.is_dark { 155 } else { 105 };
        visuals.selection.bg_fill = egui::Color32::from_rgba_unmultiplied(
            p.highlight.r(),
            p.highlight.g(),
            p.highlight.b(),
            hl_alpha,
        );
        visuals.selection.stroke = egui::Stroke::new(
            1.0_f32,
            if p.is_dark {
                egui::Color32::WHITE
            } else {
                p.text_primary
            },
        );

        style.visuals = visuals;
        ctx.set_style(style);
    }

    fn poll_events(&mut self) {
        let mut finished: Option<(String, f32, f32)> = None;
        if let Some(rx) = &self.rx {
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    RenderEvent::Progress { fraction, detail } => {
                        self.progress = fraction;
                        self.status_detail = detail;
                    }
                    RenderEvent::Done {
                        output_path,
                        duration_sec,
                        elapsed_sec,
                    } => {
                        finished = Some((output_path, duration_sec, elapsed_sec));
                    }
                    RenderEvent::Error(err) => {
                        self.is_rendering = false;
                        self.progress = 0.0;
                        self.status_detail = format!("Error: {}", err);
                    }
                }
            }
        }
        if let Some((output_path, duration_sec, elapsed_sec)) = finished {
            self.is_rendering = false;
            self.progress = 1.0;
            self.status_detail = format!(
                "Selesai • Audio {:.1}s • Render {:.1}s",
                duration_sec, elapsed_sec
            );
            if let Some(stem) = Path::new(&output_path).file_stem() {
                self.rename_buffer = stem.to_string_lossy().to_string();
            }
            self.history.retain(|item| item.path != output_path);
            self.history.insert(
                0,
                OutputHistoryItem {
                    path: output_path.clone(),
                    voice_label: VOICES[self.selected_voice_idx].label.to_string(),
                    duration_sec,
                },
            );
            self.history.truncate(20);
            self.last_output = Some(output_path);
            self.wav_scan_at = Instant::now() - Duration::from_secs(5);
        }

        if let Some(sink) = &self.sink {
            if sink.empty() && self.play_started.is_some() {
                self.play_started = None;
                self.play_accum_sec = 0.0;
            }
        }
    }

    fn resolved_output_path(&self) -> String {
        let clean_name = self.output_name.trim().trim_end_matches(".wav");
        Path::new(&self.output_dir)
            .join(format!(
                "{}.wav",
                if clean_name.is_empty() {
                    "output"
                } else {
                    clean_name
                }
            ))
            .to_string_lossy()
            .to_string()
    }

    fn start_render(&mut self) {
        if self.is_rendering {
            return;
        }
        self.save_settings();
        let voice = &VOICES[self.selected_voice_idx];
        let output_path = self.resolved_output_path();

        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.is_rendering = true;
        self.progress = 0.01;
        self.status_detail = "Memulai render...".to_string();

        let job = RenderJob {
            model_path: self.model_path.clone(),
            voices_path: self.voices_path.clone(),
            output_path,
            text: self.text.clone(),
            voice_id: voice.id.to_string(),
            lang: voice.lang.to_string(),
            speed: self.speed,
            pause_ms: self.pause_ms,
        };
        thread::spawn(move || run_render_job(job, tx));
    }

    fn check_espeak(&mut self) {
        #[cfg(windows)]
        {
            self.espeak_status = if espeak_runtime_available() {
                "DLL dan data siap digunakan".to_string()
            } else {
                "Runtime eSpeak NG tidak ditemukan".to_string()
            };
            self.espeak_checked_once = true;
            return;
        }

        #[cfg(not(windows))]
        {
            let mut cmd = std::process::Command::new("espeak-ng");
            cmd.arg("--version");
            self.espeak_status = match cmd.output() {
                Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .next()
                    .unwrap_or("Tersedia")
                    .trim()
                    .to_string(),
                Ok(_) => "Ditemukan, exit non-zero".to_string(),
                Err(_) => "Tidak ditemukan di PATH".to_string(),
            };
            self.espeak_checked_once = true;
        }
    }

    fn onnx_dll_exists() -> bool {
        if Path::new("onnxruntime.dll").exists() {
            return true;
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                if dir.join("onnxruntime.dll").exists() {
                    return true;
                }
            }
        }
        false
    }

    fn missing_asset_count(&self) -> usize {
        usize::from(!Path::new(&self.model_path).exists())
            + usize::from(!Path::new(&self.voices_path).exists())
            + usize::from(!Self::onnx_dll_exists())
    }

    fn play_file(&mut self, path: &str) {
        let duration = WavReader::open(path)
            .ok()
            .map(|r| r.duration() as f32 / r.spec().sample_rate.max(1) as f32)
            .unwrap_or(0.0);

        if let (Ok(file), Some(sink)) = (File::open(path), &self.sink) {
            sink.stop();
            sink.set_volume(self.volume);
            if let Ok(src) = Decoder::new(BufReader::new(file)) {
                sink.append(src);
                sink.play();
                self.active_audio_path = Some(path.to_string());
                self.play_duration_sec = duration;
                self.play_accum_sec = 0.0;
                self.play_started = Some(Instant::now());
            } else {
                self.status_detail = "Format audio tidak didukung.".to_string();
            }
        } else {
            self.status_detail = format!("Gagal membuka file: {}", path);
        }
    }

    fn toggle_pause(&mut self) {
        if let Some(sink) = &self.sink {
            if sink.empty() {
                return;
            }
            if sink.is_paused() {
                sink.play();
                self.play_started = Some(Instant::now());
            } else {
                sink.pause();
                if let Some(t) = self.play_started.take() {
                    self.play_accum_sec += t.elapsed().as_secs_f32();
                }
            }
        }
    }

    fn stop_playback(&mut self) {
        if let Some(sink) = &self.sink {
            sink.stop();
        }
        self.play_started = None;
        self.play_accum_sec = 0.0;
    }

    fn playback_elapsed(&self) -> f32 {
        let raw = self.play_accum_sec
            + self
                .play_started
                .map(|t| t.elapsed().as_secs_f32())
                .unwrap_or(0.0);
        if self.play_duration_sec > 0.0 {
            raw.min(self.play_duration_sec)
        } else {
            raw
        }
    }

    fn is_playing_active(&self) -> bool {
        self.sink.as_ref().map(|s| !s.empty()).unwrap_or(false)
    }

    fn is_playback_paused(&self) -> bool {
        self.sink
            .as_ref()
            .map(|s| !s.empty() && s.is_paused())
            .unwrap_or(false)
    }

    fn rename_file(&mut self, old_path: &str) {
        let new_name = self.rename_buffer.trim().trim_end_matches(".wav");
        if new_name.is_empty() {
            return;
        }
        if let Some(parent) = Path::new(old_path).parent() {
            let target = parent.join(format!("{}.wav", new_name));
            let target_str = target.to_string_lossy().to_string();
            match fs::rename(old_path, &target) {
                Ok(_) => {
                    if self
                        .last_output
                        .as_deref()
                        .is_some_and(|p| paths_match(p, old_path))
                    {
                        self.last_output = Some(target_str.clone());
                    }
                    if self
                        .active_audio_path
                        .as_deref()
                        .is_some_and(|p| paths_match(p, old_path))
                    {
                        self.active_audio_path = Some(target_str.clone());
                    }
                    for item in &mut self.history {
                        if paths_match(&item.path, old_path) {
                            item.path = target_str.clone();
                        }
                    }
                    self.wav_scan_at = Instant::now() - Duration::from_secs(5);
                    self.status_detail = format!("Diubah ke {}.wav", new_name);
                }
                Err(e) => {
                    self.status_detail = format!("Gagal rename: {}", e);
                }
            }
        }
    }

    fn delete_file(&mut self, path: &str) {
        if self
            .active_audio_path
            .as_deref()
            .is_some_and(|p| paths_match(p, path))
        {
            self.stop_playback();
            self.active_audio_path = None;
        }
        match fs::remove_file(path) {
            Ok(_) => {
                self.history.retain(|item| !paths_match(&item.path, path));
                if self
                    .last_output
                    .as_deref()
                    .is_some_and(|p| paths_match(p, path))
                {
                    self.last_output = self.history.first().map(|h| h.path.clone());
                }
                self.wav_scan_at = Instant::now() - Duration::from_secs(5);
                self.status_detail = "File dihapus.".to_string();
            }
            Err(e) => {
                self.status_detail = format!("Gagal hapus: {}", e);
            }
        }
    }

    fn draw_sidebar(&mut self, ui: &mut egui::Ui, p: Palette) {
        let mut next_tab: Option<Tab> = None;

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if let Some(tex) = &self.app_icon_tex {
                ui.add(
                    egui::Image::new(tex)
                        .fit_to_exact_size(egui::vec2(34.0, 34.0))
                        .rounding(egui::Rounding::same(8.0)),
                );
            } else {
                let (avatar_rect, _) =
                    ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::hover());
                let ac = snap_pos(avatar_rect.center());
                ui.painter().circle_filled(ac, 17.0, p.accent);
                ui.painter().text(
                    ac,
                    egui::Align2::CENTER_CENTER,
                    "KS",
                    egui::FontId::proportional(12.5),
                    egui::Color32::WHITE,
                );
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.add_space(1.5);
                ui.label(
                    egui::RichText::new("Hakuen Studio")
                        .size(13.5)
                        .strong()
                        .color(p.text_primary),
                );
                ui.label(
                    egui::RichText::new("Kokoro-82M • Lokal")
                        .size(11.0)
                        .color(p.text_muted),
                );
            });
        });

        ui.add_space(10.0);

        egui::Frame::none()
            .fill(p.bg_control)
            .rounding(egui::Rounding::same(6.0))
            .stroke(egui::Stroke::new(1.0_f32, p.divider))
            .inner_margin(egui::Margin::symmetric(8.0, 5.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (icon_rect, _) =
                        ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                    let c = snap_pos(icon_rect.center()) + egui::vec2(-1.0, -1.0);
                    ui.painter()
                        .circle_stroke(c, 4.0, egui::Stroke::new(1.4_f32, p.text_muted));
                    ui.painter().line_segment(
                        [c + egui::vec2(3.0, 3.0), c + egui::vec2(5.5, 5.5)],
                        egui::Stroke::new(1.4_f32, p.text_muted),
                    );
                    let has_q = !self.search_query.is_empty();
                    let edit_w = (ui.available_width() - if has_q { 22.0 } else { 0.0 }).max(40.0);
                    ui.add_sized(
                        egui::vec2(edit_w, 16.0),
                        egui::TextEdit::singleline(&mut self.search_query)
                            .frame(false)
                            .font(egui::FontId::proportional(12.5))
                            .hint_text("Search"),
                    );
                    if has_q {
                        let (clr_rect, clr_resp) =
                            ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::click());
                        let cc = snap_pos(clr_rect.center());
                        ui.painter().circle_filled(cc, 6.0, p.text_muted);
                        let stroke_x = egui::Stroke::new(1.2_f32, p.bg_control);
                        ui.painter().line_segment(
                            [cc + egui::vec2(-2.0, -2.0), cc + egui::vec2(2.0, 2.0)],
                            stroke_x,
                        );
                        ui.painter().line_segment(
                            [cc + egui::vec2(2.0, -2.0), cc + egui::vec2(-2.0, 2.0)],
                            stroke_x,
                        );
                        if clr_resp.clicked() {
                            self.search_query.clear();
                        }
                    }
                });
            });

        ui.add_space(10.0);
        card_divider(ui, p);
        ui.add_space(6.0);

        let q = self.search_query.trim().to_lowercase();
        let voice_matches = if q.is_empty() {
            0
        } else {
            VOICES
                .iter()
                .filter(|v| {
                    v.label.to_lowercase().contains(&q)
                        || v.id.to_lowercase().contains(&q)
                        || v.lang.to_lowercase().contains(&q)
                })
                .count()
        };
        let icon_style = self.icon_style;

        egui::ScrollArea::vertical()
            .id_salt("sidebar_nav")
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                for tab in Tab::GROUP_MAIN {
                    let visible = q.is_empty()
                        || tab.title().to_lowercase().contains(&q)
                        || (tab == Tab::Voices && voice_matches > 0);
                    if !visible {
                        continue;
                    }
                    let badge = if tab == Tab::Voices && voice_matches > 0 {
                        Some(voice_matches)
                    } else {
                        None
                    };
                    if draw_nav_row(ui, tab, self.active_tab == tab, badge, icon_style, p) {
                        next_tab = Some(tab);
                    }
                }

                ui.add_space(8.0);
                card_divider(ui, p);
                ui.add_space(8.0);

                for tab in Tab::GROUP_SYSTEM {
                    if !q.is_empty() && !tab.title().to_lowercase().contains(&q) {
                        continue;
                    }
                    if draw_nav_row(ui, tab, self.active_tab == tab, None, icon_style, p) {
                        next_tab = Some(tab);
                    }
                }
                ui.add_space(16.0);
            });

        if let Some(tab) = next_tab {
            self.navigate(tab);
        }
    }

    fn draw_header(&mut self, ui: &mut egui::Ui, p: Palette) {
        let can_back = self.nav_index > 0;
        let can_fwd = self.nav_index + 1 < self.nav_history.len();

        ui.horizontal(|ui| {
            ui.set_height(44.0);
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.add_space(10.0);

            if draw_nav_chevron_btn(ui, true, can_back, p).clicked() && can_back {
                self.go_back();
            }
            if draw_nav_chevron_btn(ui, false, can_fwd, p).clicked() && can_fwd {
                self.go_forward();
            }

            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(self.active_tab.title())
                    .size(16.0)
                    .strong()
                    .color(p.text_primary),
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(10.0);
                let btn_text = if self.is_rendering {
                    "Rendering..."
                } else {
                    "Generate Audio"
                };
                let btn =
                    egui::Button::new(egui::RichText::new(btn_text).size(12.5).strong().color(
                        if self.is_rendering {
                            p.text_muted
                        } else {
                            egui::Color32::WHITE
                        },
                    ))
                    .fill(if self.is_rendering {
                        p.bg_control
                    } else {
                        p.accent
                    })
                    .stroke(egui::Stroke::NONE)
                    .min_size(egui::vec2(124.0, 28.0))
                    .rounding(egui::Rounding::same(6.0));
                if ui.add_enabled(!self.is_rendering, btn).clicked() {
                    self.start_render();
                }
            });
        });

        card_divider(ui, p);
    }

    fn draw_studio_page(&mut self, ui: &mut egui::Ui, p: Palette) {
        let words = self.text.split_whitespace().count();
        let chars = self.text.len();
        let est_sec = estimate_duration_sec(words, &self.text, self.speed, self.pause_ms);

        section_title(ui, "Naskah", p);
        card_frame(ui, p, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "{} kata • {} karakter • Est. {:.1}s",
                        words, chars, est_sec
                    ))
                    .size(12.0)
                    .color(p.text_muted),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("Bersihkan")
                                    .size(11.5)
                                    .color(p.text_muted),
                            )
                            .fill(p.bg_control)
                            .rounding(egui::Rounding::same(6.0)),
                        )
                        .clicked()
                    {
                        self.text.clear();
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("Load .txt")
                                    .size(11.5)
                                    .color(p.text_primary),
                            )
                            .fill(p.bg_control)
                            .rounding(egui::Rounding::same(6.0)),
                        )
                        .clicked()
                    {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("Text File", &["txt", "md"])
                            .pick_file()
                        {
                            if let Ok(content) = fs::read_to_string(path) {
                                self.text = content;
                            }
                        }
                    }
                });
            });
            card_divider(ui, p);
            let font = if self.editor_mono {
                egui::FontId::monospace(self.editor_font_size)
            } else {
                egui::FontId::proportional(self.editor_font_size)
            };
            ui.add(
                egui::TextEdit::multiline(&mut self.text)
                    .frame(false)
                    .desired_rows(8)
                    .desired_width(f32::INFINITY)
                    .font(font)
                    .text_color(p.text_primary)
                    .hint_text("Tempel naskah di sini..."),
            );
        });

        ui.add_space(14.0);
        section_title(ui, "Konfigurasi Cepat", p);
        card_frame(ui, p, |ui| {
            let active_lang = VOICES[self.selected_voice_idx].lang;
            let mut voice_changed = false;
            card_row(ui, "Suara", Some(active_lang), p, |ui| {
                egui::ComboBox::from_id_salt("studio_voice_combo")
                    .selected_text(VOICES[self.selected_voice_idx].label)
                    .width(215.0)
                    .show_ui(ui, |ui| {
                        for (i, v) in VOICES.iter().enumerate() {
                            if ui
                                .selectable_value(&mut self.selected_voice_idx, i, v.label)
                                .changed()
                            {
                                voice_changed = true;
                            }
                        }
                    });
            });
            if voice_changed {
                self.save_settings();
            }
            card_divider(ui, p);

            let mut cfg_released = false;
            card_row(ui, "Speed", Some("Kecepatan narasi"), p, |ui| {
                slider_value_label(ui, &format!("{:.2}x", self.speed), p);
                let r = add_stable_slider(
                    ui,
                    egui::Slider::new(&mut self.speed, 0.7..=1.4).show_value(false),
                );
                paint_slider_thumb(ui, &r, (self.speed - 0.7) / 0.7, p);
                if r.drag_stopped() {
                    cfg_released = true;
                }
            });
            card_divider(ui, p);

            card_row(
                ui,
                "Jeda Antar Kalimat",
                Some("Jeda dasar; tanda baca menyesuaikan"),
                p,
                |ui| {
                    slider_value_label(ui, &format!("{} ms", self.pause_ms), p);
                    let r = add_stable_slider(
                        ui,
                        egui::Slider::new(&mut self.pause_ms, 0..=1000).show_value(false),
                    );
                    paint_slider_thumb(ui, &r, self.pause_ms as f32 / 1000.0, p);
                    if r.drag_stopped() {
                        cfg_released = true;
                    }
                },
            );
            if cfg_released {
                self.save_settings();
            }
            card_divider(ui, p);

            let dir_display = self.output_dir.clone();
            let mut save_output = false;
            card_row(ui, "Output File", Some(&dir_display), p, |ui| {
                if ui.button("Folder").clicked() {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        self.output_dir = dir.to_string_lossy().to_string();
                        save_output = true;
                    }
                }
                ui.label(egui::RichText::new(".wav").color(p.text_muted).monospace());
                let r =
                    ui.add(egui::TextEdit::singleline(&mut self.output_name).desired_width(145.0));
                if r.lost_focus() {
                    save_output = true;
                }
            });
            if save_output {
                self.save_settings();
            }
        });

        ui.add_space(14.0);
        section_title(ui, "Render", p);
        card_frame(ui, p, |ui| {
            let clamped = self.progress.clamp(0.0, 1.0);
            draw_slim_progress_bar(ui, clamped, p);
            ui.add_space(2.0);
            let (_, st_rect) = ui.allocate_space(egui::vec2(ui.available_width(), 18.0));
            let mut pct_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(st_rect)
                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
            );
            pct_ui.label(
                egui::RichText::new(format!("{:.0}%", clamped * 100.0))
                    .size(12.0)
                    .monospace()
                    .color(if clamped > 0.0 {
                        p.text_primary
                    } else {
                        p.text_muted
                    }),
            );
            let st_left_max = if pct_ui.min_rect().is_positive() {
                (pct_ui.min_rect().min.x - 10.0).max(st_rect.min.x + 60.0)
            } else {
                st_rect.max.x
            };
            let mut st_left_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(egui::Rect::from_min_max(
                        st_rect.min,
                        egui::pos2(st_left_max, st_rect.max.y),
                    ))
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            let resp = st_left_ui.add(
                egui::Label::new(
                    egui::RichText::new(&self.status_detail)
                        .size(12.0)
                        .color(p.text_muted),
                )
                .truncate(),
            );
            if self.status_detail.len() > 40 {
                resp.on_hover_text(&self.status_detail);
            }
        });

        if let Some(last) = self.last_output.clone() {
            ui.add_space(14.0);
            self.draw_last_output_card(ui, &last, p);
        }
    }

    fn draw_voices_page(&mut self, ui: &mut egui::Ui, p: Palette) {
        let q = self.search_query.trim().to_lowercase();
        section_title(ui, "Filter Bahasa", p);
        card_frame(ui, p, |ui| {
            card_row_sized(ui, "Bahasa", None, 72.0, p, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                ui.horizontal_wrapped(|ui| {
                    for language in Language::FILTERS.iter().rev() {
                        let active = self.voice_language == *language;
                        let fill = if active { p.accent } else { p.bg_control };
                        let fg = if active {
                            egui::Color32::WHITE
                        } else {
                            p.text_primary
                        };
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(language.label()).size(12.0).color(fg),
                                )
                                .fill(fill)
                                .stroke(if active {
                                    egui::Stroke::NONE
                                } else {
                                    egui::Stroke::new(1.0_f32, p.divider)
                                })
                                .rounding(egui::Rounding::same(6.0)),
                            )
                            .clicked()
                        {
                            self.voice_language = *language;
                            if *language != Language::All
                                && !language.matches(VOICES[self.selected_voice_idx].language)
                            {
                                if let Some(index) = VOICES
                                    .iter()
                                    .position(|voice| language.matches(voice.language))
                                {
                                    self.selected_voice_idx = index;
                                }
                            }
                        }
                    }
                });
            });
            if matches!(self.voice_language, Language::Japanese | Language::Mandarin) {
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(
                        "Fonemisasi memakai eSpeak NG; hasil bisa berbeda dari pipeline resmi Kokoro.",
                    )
                    .size(11.0)
                    .color(p.text_muted),
                );
            }
        });

        ui.add_space(14.0);
        let visible_voice_count = VOICES
            .iter()
            .filter(|voice| self.voice_language.matches(voice.language))
            .count();
        let voice_section_title = format!("Voice Library ({visible_voice_count})");
        section_title(ui, &voice_section_title, p);
        let mut changed = false;
        card_frame(ui, p, |ui| {
            let mut count = 0usize;
            for (idx, v) in VOICES.iter().enumerate() {
                if !self.voice_language.matches(v.language) {
                    continue;
                }
                if !q.is_empty()
                    && !v.label.to_lowercase().contains(&q)
                    && !v.id.to_lowercase().contains(&q)
                    && !v.lang.to_lowercase().contains(&q)
                    && !v.language.label().to_lowercase().contains(&q)
                {
                    continue;
                }
                if count > 0 {
                    card_divider(ui, p);
                }
                count += 1;
                let selected = self.selected_voice_idx == idx;
                let (row_rect, resp) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 40.0),
                    egui::Sense::click(),
                );
                let snapped = snap_rect(row_rect);
                if selected {
                    ui.painter().rect_filled(
                        snapped,
                        egui::Rounding::same(6.0),
                        egui::Color32::from_rgba_unmultiplied(
                            p.accent.r(),
                            p.accent.g(),
                            p.accent.b(),
                            28,
                        ),
                    );
                } else if resp.hovered() {
                    ui.painter()
                        .rect_filled(snapped, egui::Rounding::same(6.0), p.bg_hover);
                }
                let text_clip = egui::Rect::from_min_max(
                    snapped.min,
                    egui::pos2(
                        (snapped.max.x - if selected { 80.0 } else { 32.0 })
                            .max(snapped.min.x + 24.0),
                        snapped.max.y,
                    ),
                );
                let cp = ui.painter().with_clip_rect(text_clip);
                cp.text(
                    egui::pos2(snapped.min.x + 8.0, (snapped.center().y - 7.0).round()),
                    egui::Align2::LEFT_CENTER,
                    v.label,
                    egui::FontId::proportional(13.0),
                    p.text_primary,
                );
                cp.text(
                    egui::pos2(snapped.min.x + 8.0, (snapped.center().y + 8.0).round()),
                    egui::Align2::LEFT_CENTER,
                    format!("{} • {}", v.id, v.lang),
                    egui::FontId::monospace(10.5),
                    p.text_muted,
                );
                draw_radio_dot(
                    ui.painter(),
                    snap_pos(egui::pos2(snapped.max.x - 14.0, snapped.center().y)),
                    selected,
                    p,
                );
                if resp.clicked() {
                    self.selected_voice_idx = idx;
                    changed = true;
                }
            }
            if count == 0 {
                ui.label(
                    egui::RichText::new("Tidak ada suara yang cocok dengan filter.")
                        .size(12.5)
                        .color(p.text_muted),
                );
            }
        });
        if changed {
            self.save_settings();
        }
    }

    fn draw_prosody_page(&mut self, ui: &mut egui::Ui, p: Palette) {
        let words = self.text.split_whitespace().count();
        let chunks = count_chunks(&self.text);
        let est_sec = estimate_duration_sec(words, &self.text, self.speed, self.pause_ms);
        let mut save_needed = false;

        section_title(ui, "Tempo & Jeda", p);
        card_frame(ui, p, |ui| {
            card_row(ui, "Preset", Some("Kombinasi cepat"), p, |ui| {
                let presets = [
                    ("Shorts", 1.25_f32, 180_u32),
                    ("Cepat", 1.15_f32, 220_u32),
                    ("Normal", 1.00_f32, 250_u32),
                    ("Lambat", 0.85_f32, 350_u32),
                ];
                for (name, spd, pause) in presets {
                    let active = (self.speed - spd).abs() < 0.01 && self.pause_ms == pause;
                    let fill = if active { p.accent } else { p.bg_control };
                    let fg = if active {
                        egui::Color32::WHITE
                    } else {
                        p.text_primary
                    };
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new(name).size(12.0).color(fg))
                                .fill(fill)
                                .stroke(if active {
                                    egui::Stroke::NONE
                                } else {
                                    egui::Stroke::new(1.0_f32, p.divider)
                                })
                                .rounding(egui::Rounding::same(6.0)),
                        )
                        .clicked()
                    {
                        self.speed = spd;
                        self.pause_ms = pause;
                        save_needed = true;
                    }
                }
            });
            card_divider(ui, p);
            card_row(ui, "Speed", Some("Rentang 0.70x hingga 1.40x"), p, |ui| {
                slider_value_label(ui, &format!("{:.2}x", self.speed), p);
                let r = add_stable_slider(
                    ui,
                    egui::Slider::new(&mut self.speed, 0.7..=1.4).show_value(false),
                );
                paint_slider_thumb(ui, &r, (self.speed - 0.7) / 0.7, p);
                if r.drag_stopped() {
                    save_needed = true;
                }
            });
            card_divider(ui, p);
            card_row(
                ui,
                "Jeda Antar Kalimat",
                Some("Jeda dasar, disesuaikan oleh tanda baca"),
                p,
                |ui| {
                    slider_value_label(ui, &format!("{} ms", self.pause_ms), p);
                    let r = add_stable_slider(
                        ui,
                        egui::Slider::new(&mut self.pause_ms, 0..=1000).show_value(false),
                    );
                    paint_slider_thumb(ui, &r, self.pause_ms as f32 / 1000.0, p);
                    if r.drag_stopped() {
                        save_needed = true;
                    }
                },
            );
        });

        ui.add_space(14.0);
        section_title(ui, "Analisis Naskah", p);
        card_frame(ui, p, |ui| {
            card_row(
                ui,
                "Total Segmen",
                Some("Dipotong mengikuti tanda baca"),
                p,
                |ui| {
                    ui.label(
                        egui::RichText::new(format!("{} chunk", chunks))
                            .monospace()
                            .color(p.text_primary),
                    );
                },
            );
            card_divider(ui, p);
            card_row(
                ui,
                "Estimasi Durasi",
                Some("Dihitung dari kata, speed, & jeda"),
                p,
                |ui| {
                    ui.label(
                        egui::RichText::new(format!("{:.1} detik", est_sec))
                            .monospace()
                            .color(p.text_primary),
                    );
                },
            );
        });

        if save_needed {
            self.save_settings();
        }
    }

    fn draw_output_page(&mut self, ui: &mut egui::Ui, p: Palette) {
        let resolved = self.resolved_output_path();
        let mut save_needed = false;

        section_title(ui, "File Tujuan", p);
        card_frame(ui, p, |ui| {
            card_row(
                ui,
                "Nama File",
                Some("Ekstensi otomatis .wav (24 kHz mono)"),
                p,
                |ui| {
                    ui.label(egui::RichText::new(".wav").color(p.text_muted).monospace());
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut self.output_name).desired_width(170.0),
                    );
                    if r.lost_focus() {
                        save_needed = true;
                    }
                },
            );
            card_divider(ui, p);
            let dir_copy = self.output_dir.clone();
            card_row(ui, "Folder Penyimpanan", Some(&dir_copy), p, |ui| {
                if ui.button("Buka").clicked() {
                    open_in_file_manager(&dir_copy);
                }
                if ui.button("Pilih Folder").clicked() {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        self.output_dir = dir.to_string_lossy().to_string();
                        save_needed = true;
                    }
                }
            });
            card_divider(ui, p);
            card_row(ui, "Path Lengkap", Some(&resolved), p, |ui| {
                if ui.button("Reset").clicked() {
                    self.output_dir = ".".to_string();
                    save_needed = true;
                }
            });
        });

        if save_needed {
            self.save_settings();
        }

        if let Some(last) = self.last_output.clone() {
            ui.add_space(14.0);
            self.draw_last_output_card(ui, &last, p);
        }

        if !self.history.is_empty() {
            ui.add_space(14.0);
            section_title(ui, "Riwayat Render", p);
            let mut to_play: Option<String> = None;
            let mut to_delete: Option<String> = None;
            card_frame(ui, p, |ui| {
                for (idx, item) in self.history.iter().enumerate() {
                    if idx > 0 {
                        card_divider(ui, p);
                    }
                    let name = Path::new(&item.path)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| item.path.clone());
                    let sub = format!("{} • {:.1}s", item.voice_label, item.duration_sec);
                    card_row(ui, &name, Some(&sub), p, |ui| {
                        if ui.button("Hapus").clicked() {
                            to_delete = Some(item.path.clone());
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("Play").color(egui::Color32::WHITE),
                                )
                                .fill(p.accent)
                                .stroke(egui::Stroke::NONE)
                                .rounding(egui::Rounding::same(6.0)),
                            )
                            .clicked()
                        {
                            to_play = Some(item.path.clone());
                        }
                    });
                }
            });
            if let Some(path) = to_play {
                self.play_file(&path);
            }
            if let Some(path) = to_delete {
                self.delete_file(&path);
            }
        }
    }

    fn refresh_player_library(&mut self) {
        self.local_wavs = find_local_wavs(&self.output_dir);
        self.wav_meta.clear();
        for path in &self.local_wavs {
            self.wav_meta.insert(path.clone(), read_wav_meta(path));
        }
        self.wav_scan_at = Instant::now();

        let active_missing = self
            .active_audio_path
            .as_deref()
            .is_some_and(|path| !Path::new(path).is_file());
        if self.active_audio_path.is_none() || (active_missing && !self.is_playing_active()) {
            self.active_audio_path = self
                .last_output
                .clone()
                .filter(|path| Path::new(path).is_file())
                .or_else(|| self.local_wavs.first().cloned());
        }
        if !self.is_playing_active() {
            if let Some(ap) = self.active_audio_path.clone() {
                self.play_duration_sec = wav_meta_for(&self.wav_meta, &ap)
                    .map(|m| m.duration_sec)
                    .unwrap_or(0.0);
            } else {
                self.play_duration_sec = 0.0;
            }
        }
    }

    fn draw_player_page(&mut self, ui: &mut egui::Ui, p: Palette) {
        if self.wav_scan_at.elapsed() >= Duration::from_secs(2) {
            self.refresh_player_library();
        }

        let active_path = self
            .active_audio_path
            .clone()
            .filter(|path| Path::new(path).is_file())
            .or_else(|| {
                self.last_output
                    .clone()
                    .filter(|path| Path::new(path).is_file())
            });
        let active_meta = active_path
            .as_deref()
            .and_then(|path| wav_meta_for(&self.wav_meta, path).copied());
        let active_voice = active_path.as_deref().and_then(|ap| {
            self.history
                .iter()
                .find(|item| paths_match(&item.path, ap))
                .map(|item| item.voice_label.clone())
        });
        let is_playing = self.is_playing_active();
        let is_paused = self.is_playback_paused();
        let elapsed = self.playback_elapsed();
        let duration = if is_playing && self.play_duration_sec > 0.0 {
            self.play_duration_sec
        } else {
            active_meta
                .map(|m| m.duration_sec)
                .filter(|d| *d > 0.0)
                .unwrap_or(self.play_duration_sec)
        };
        let track_count = self.local_wavs.len();
        let active_idx = active_path.as_deref().and_then(|ap| {
            self.local_wavs
                .iter()
                .position(|item| paths_match(item, ap))
        });

        let mut requested_seek: Option<f32> = None;
        let mut requested_play: Option<String> = None;
        let mut toggle_pause = false;
        let mut stop_now = false;
        let mut move_track = 0isize;
        let mut new_volume = self.volume;
        let mut volume_changed = false;
        let mut save_volume = false;
        let mut refresh_now = false;
        let mut open_folder = false;

        section_title(ui, "Now Playing", p);
        card_frame(ui, p, |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;

            let (_, header_rect) = ui.allocate_space(egui::vec2(ui.available_width(), 42.0));
            let badge_rect = snap_rect(egui::Rect::from_min_size(
                header_rect.min,
                egui::vec2(42.0, 42.0),
            ));
            let badge_bg = egui::Color32::from_rgba_unmultiplied(
                p.accent.r(),
                p.accent.g(),
                p.accent.b(),
                if p.is_dark { 42 } else { 26 },
            );
            let badge_border = egui::Color32::from_rgba_unmultiplied(
                p.accent.r(),
                p.accent.g(),
                p.accent.b(),
                if p.is_dark { 90 } else { 65 },
            );
            ui.painter()
                .rect_filled(badge_rect, egui::Rounding::same(8.0), badge_bg);
            ui.painter().rect_stroke(
                badge_rect.shrink(0.5),
                egui::Rounding::same(8.0),
                egui::Stroke::new(1.0_f32, badge_border),
            );
            let anim_time = ui.input(|i| i.time);
            paint_eq_bars(
                ui.painter(),
                badge_rect.center(),
                4,
                2.5,
                2.5,
                16.0,
                is_playing && !is_paused,
                anim_time,
                p.accent,
            );

            let (status_label, status_col) = if is_playing && !is_paused {
                ("Playing", egui::Color32::from_rgb(48, 209, 88))
            } else if is_paused {
                ("Paused", egui::Color32::from_rgb(255, 149, 0))
            } else if active_path.is_some() {
                ("Ready", p.text_muted)
            } else {
                ("Empty", p.text_muted)
            };
            let pill_font = egui::FontId::proportional(11.0);
            let pill_galley = ui
                .painter()
                .layout_no_wrap(status_label.to_string(), pill_font.clone(), status_col);
            let pill_w = pill_galley.size().x.ceil() + 24.0;
            let pill_rect = snap_rect(egui::Rect::from_center_size(
                egui::pos2(header_rect.max.x - pill_w * 0.5, header_rect.center().y),
                egui::vec2(pill_w, 22.0),
            ));
            ui.painter()
                .rect_filled(pill_rect, egui::Rounding::same(11.0), p.bg_control);
            ui.painter().rect_stroke(
                pill_rect.shrink(0.5),
                egui::Rounding::same(11.0),
                egui::Stroke::new(1.0_f32, p.divider),
            );
            ui.painter().circle_filled(
                snap_pos(egui::pos2(pill_rect.min.x + 10.0, pill_rect.center().y)),
                3.0,
                status_col,
            );
            ui.painter().text(
                egui::pos2((pill_rect.min.x + 17.0).round(), pill_rect.center().y.round()),
                egui::Align2::LEFT_CENTER,
                status_label,
                pill_font,
                p.text_primary,
            );

            let title_clip = egui::Rect::from_min_max(
                egui::pos2(badge_rect.max.x + 12.0, header_rect.min.y),
                egui::pos2(
                    (pill_rect.min.x - 12.0).max(badge_rect.max.x + 40.0),
                    header_rect.max.y,
                ),
            );
            let title_text = active_path
                .as_deref()
                .and_then(|path| Path::new(path).file_stem())
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| "Belum ada audio dipilih".to_string());
            let meta_text = match (&active_path, active_meta) {
                (Some(_), Some(m)) => {
                    let mut parts = Vec::with_capacity(4);
                    if let Some(voice) = &active_voice {
                        parts.push(voice.clone());
                    }
                    if m.sample_rate > 0 {
                        parts.push(format!("{:.1} kHz", m.sample_rate as f32 / 1000.0));
                    }
                    if m.channels == 1 {
                        parts.push("Mono".to_string());
                    } else if m.channels == 2 {
                        parts.push("Stereo".to_string());
                    }
                    if m.size_bytes > 0 {
                        parts.push(format_file_size(m.size_bytes));
                    }
                    if parts.is_empty() {
                        "File WAV".to_string()
                    } else {
                        parts.join(" • ")
                    }
                }
                (Some(_), None) => "File WAV".to_string(),
                _ => "Pilih file di daftar atau render dari Studio".to_string(),
            };
            let title_painter = ui.painter().with_clip_rect(title_clip);
            title_painter.text(
                egui::pos2(title_clip.min.x, (title_clip.center().y - 8.5).round()),
                egui::Align2::LEFT_CENTER,
                &title_text,
                egui::FontId::proportional(14.0),
                if active_path.is_some() {
                    p.text_primary
                } else {
                    p.text_muted
                },
            );
            title_painter.text(
                egui::pos2(title_clip.min.x, (title_clip.center().y + 9.0).round()),
                egui::Align2::LEFT_CENTER,
                &meta_text,
                egui::FontId::monospace(10.5),
                p.text_muted,
            );
            if let Some(path) = active_path.as_deref() {
                ui.interact(
                    title_clip,
                    ui.id().with("player_title_hover"),
                    egui::Sense::hover(),
                )
                .on_hover_text(path.trim_start_matches(r"\\?\"));
            }

            let seek_enabled = active_path.is_some() && duration > 0.0;
            let (_, seek_row) = ui.allocate_space(egui::vec2(ui.available_width(), 20.0));
            let time_w = 42.0;
            let seek_rect = egui::Rect::from_min_max(
                egui::pos2(seek_row.min.x + time_w + 8.0, seek_row.min.y),
                egui::pos2(
                    (seek_row.max.x - time_w - 8.0).max(seek_row.min.x + time_w + 48.0),
                    seek_row.max.y,
                ),
            );
            let seek_sense = if seek_enabled {
                egui::Sense::click_and_drag()
            } else {
                egui::Sense::hover()
            };
            let seek_resp = ui.interact(seek_rect, ui.id().with("player_seek"), seek_sense);
            let seek_drag_id = ui.id().with("player_seek_drag");

            let rail_h = if seek_enabled && (seek_resp.hovered() || seek_resp.dragged()) {
                6.0
            } else {
                4.0
            };
            let bar = egui::Rect::from_center_size(
                seek_rect.center(),
                egui::vec2(seek_rect.width(), rail_h),
            );

            let mut preview_frac: Option<f32> = None;
            if seek_enabled {
                if seek_resp.dragged() {
                    if let Some(pos) = seek_resp.interact_pointer_pos() {
                        let frac = ((pos.x - bar.left()) / bar.width().max(1.0)).clamp(0.0, 1.0);
                        ui.data_mut(|d| d.insert_temp(seek_drag_id, frac));
                        preview_frac = Some(frac);
                    }
                } else if seek_resp.drag_stopped() {
                    let cached = ui.data_mut(|d| d.remove_temp::<f32>(seek_drag_id));
                    let frac = seek_resp
                        .interact_pointer_pos()
                        .map(|pos| ((pos.x - bar.left()) / bar.width().max(1.0)).clamp(0.0, 1.0))
                        .or(cached);
                    if let Some(f) = frac {
                        requested_seek = Some(f * duration);
                        preview_frac = Some(f);
                    }
                } else if seek_resp.clicked() {
                    if let Some(pos) = seek_resp.interact_pointer_pos() {
                        let frac = ((pos.x - bar.left()) / bar.width().max(1.0)).clamp(0.0, 1.0);
                        requested_seek = Some(frac * duration);
                        preview_frac = Some(frac);
                    }
                }
            }

            let frac = preview_frac.unwrap_or_else(|| {
                if duration > 0.0 {
                    (elapsed / duration).clamp(0.0, 1.0)
                } else {
                    0.0
                }
            });
            let display_elapsed = if duration > 0.0 {
                frac * duration
            } else {
                0.0
            };

            ui.painter().text(
                egui::pos2(seek_row.min.x, seek_row.center().y.round()),
                egui::Align2::LEFT_CENTER,
                format_time(display_elapsed),
                egui::FontId::monospace(11.0),
                if seek_resp.dragged() || is_playing {
                    p.text_primary
                } else {
                    p.text_muted
                },
            );
            ui.painter().text(
                egui::pos2(seek_row.max.x, seek_row.center().y.round()),
                egui::Align2::RIGHT_CENTER,
                format_time(duration),
                egui::FontId::monospace(11.0),
                p.text_muted,
            );

            ui.painter()
                .rect_filled(bar, egui::Rounding::same(rail_h * 0.5), p.divider);
            if frac > 0.0 {
                let filled = egui::Rect::from_min_size(
                    bar.min,
                    egui::vec2((bar.width() * frac).max(rail_h), rail_h),
                );
                ui.painter()
                    .rect_filled(filled, egui::Rounding::same(rail_h * 0.5), p.accent);
            }
            if seek_enabled {
                let thumb_r = if seek_resp.hovered() || seek_resp.dragged() {
                    6.5
                } else {
                    5.0
                };
                let thumb_pos = egui::pos2(bar.left() + bar.width() * frac, bar.center().y);
                ui.painter()
                    .circle_filled(thumb_pos, thumb_r, egui::Color32::WHITE);
                ui.painter().circle_stroke(
                    thumb_pos,
                    thumb_r,
                    egui::Stroke::new(1.5_f32, p.accent),
                );
                let seek_resp = seek_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                if let Some(hpos) = seek_resp.hover_pos() {
                    if !seek_resp.dragged() {
                        let hf = ((hpos.x - bar.left()) / bar.width().max(1.0)).clamp(0.0, 1.0);
                        seek_resp.on_hover_text(format_time(hf * duration));
                    }
                }
            }

            card_divider(ui, p);

            let (_, ctrl_row) = ui.allocate_space(egui::vec2(ui.available_width(), 40.0));
            let center_x = ctrl_row.center().x.round();
            let center_y = ctrl_row.center().y.round();

            let stop_rect = snap_rect(egui::Rect::from_center_size(
                egui::pos2(ctrl_row.min.x + 14.0, center_y),
                egui::vec2(28.0, 28.0),
            ));
            let stop_resp = ui.interact(
                stop_rect,
                ui.id().with("player_stop_btn"),
                if is_playing {
                    egui::Sense::click()
                } else {
                    egui::Sense::hover()
                },
            );
            let stop_bg = if is_playing && stop_resp.hovered() {
                p.bg_control_hover
            } else {
                p.bg_control
            };
            ui.painter()
                .rect_filled(stop_rect, egui::Rounding::same(6.0), stop_bg);
            ui.painter().rect_stroke(
                stop_rect.shrink(0.5),
                egui::Rounding::same(6.0),
                egui::Stroke::new(1.0_f32, p.divider),
            );
            let disabled_fg = egui::Color32::from_rgba_unmultiplied(
                p.text_muted.r(),
                p.text_muted.g(),
                p.text_muted.b(),
                105,
            );
            paint_transport_icon(
                ui.painter(),
                stop_rect.center(),
                TransportIcon::Stop,
                0.95,
                if is_playing {
                    p.text_primary
                } else {
                    disabled_fg
                },
            );
            if is_playing
                && stop_resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("Stop")
                    .clicked()
            {
                stop_now = true;
            }
            if track_count > 0 {
                let idx_label = match active_idx {
                    Some(i) => format!("{} / {}", i + 1, track_count),
                    None => format!("- / {}", track_count),
                };
                ui.painter().text(
                    egui::pos2(stop_rect.max.x + 10.0, center_y),
                    egui::Align2::LEFT_CENTER,
                    idx_label,
                    egui::FontId::monospace(11.0),
                    p.text_muted,
                );
            }

            let can_skip = track_count > 1;
            let prev_rect = snap_rect(egui::Rect::from_center_size(
                egui::pos2(center_x - 42.0, center_y),
                egui::vec2(30.0, 30.0),
            ));
            let play_rect = snap_rect(egui::Rect::from_center_size(
                egui::pos2(center_x, center_y),
                egui::vec2(38.0, 38.0),
            ));
            let next_rect = snap_rect(egui::Rect::from_center_size(
                egui::pos2(center_x + 42.0, center_y),
                egui::vec2(30.0, 30.0),
            ));

            let prev_resp = ui.interact(
                prev_rect,
                ui.id().with("player_prev_btn"),
                if can_skip {
                    egui::Sense::click()
                } else {
                    egui::Sense::hover()
                },
            );
            ui.painter().circle_filled(
                prev_rect.center(),
                15.0,
                if can_skip && prev_resp.hovered() {
                    p.bg_control_hover
                } else {
                    p.bg_control
                },
            );
            ui.painter().circle_stroke(
                prev_rect.center(),
                14.5,
                egui::Stroke::new(1.0_f32, p.divider),
            );
            paint_transport_icon(
                ui.painter(),
                prev_rect.center(),
                TransportIcon::Prev,
                0.95,
                if can_skip {
                    p.text_primary
                } else {
                    disabled_fg
                },
            );
            if can_skip
                && prev_resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("Previous")
                    .clicked()
            {
                move_track = -1;
            }

            let can_play = active_path.is_some();
            let play_resp = ui.interact(
                play_rect,
                ui.id().with("player_play_btn"),
                if can_play {
                    egui::Sense::click()
                } else {
                    egui::Sense::hover()
                },
            );
            let play_bg = if !can_play {
                p.bg_control
            } else if play_resp.hovered() {
                lighten_color(p.accent, 18)
            } else {
                p.accent
            };
            ui.painter()
                .circle_filled(play_rect.center(), 19.0, play_bg);
            paint_transport_icon(
                ui.painter(),
                play_rect.center(),
                if is_playing && !is_paused {
                    TransportIcon::Pause
                } else {
                    TransportIcon::Play
                },
                1.2,
                if can_play {
                    contrast_on(play_bg)
                } else {
                    disabled_fg
                },
            );
            if can_play {
                let tip = if is_playing && !is_paused {
                    "Pause"
                } else {
                    "Play"
                };
                if play_resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(tip)
                    .clicked()
                {
                    if is_playing {
                        toggle_pause = true;
                    } else if let Some(path) = active_path.clone() {
                        requested_play = Some(path);
                    }
                }
            }

            let next_resp = ui.interact(
                next_rect,
                ui.id().with("player_next_btn"),
                if can_skip {
                    egui::Sense::click()
                } else {
                    egui::Sense::hover()
                },
            );
            ui.painter().circle_filled(
                next_rect.center(),
                15.0,
                if can_skip && next_resp.hovered() {
                    p.bg_control_hover
                } else {
                    p.bg_control
                },
            );
            ui.painter().circle_stroke(
                next_rect.center(),
                14.5,
                egui::Stroke::new(1.0_f32, p.divider),
            );
            paint_transport_icon(
                ui.painter(),
                next_rect.center(),
                TransportIcon::Next,
                0.95,
                if can_skip {
                    p.text_primary
                } else {
                    disabled_fg
                },
            );
            if can_skip
                && next_resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("Next")
                    .clicked()
            {
                move_track = 1;
            }

            let vol_pct_w = 38.0;
            let vol_slider_w = 88.0;
            let mute_btn_sz = 24.0;
            let vol_pct_rect = egui::Rect::from_min_max(
                egui::pos2(ctrl_row.max.x - vol_pct_w, center_y - 12.0),
                egui::pos2(ctrl_row.max.x, center_y + 12.0),
            );
            let vol_rect = egui::Rect::from_min_max(
                egui::pos2(vol_pct_rect.min.x - 6.0 - vol_slider_w, center_y - 10.0),
                egui::pos2(vol_pct_rect.min.x - 6.0, center_y + 10.0),
            );
            let mute_rect = snap_rect(egui::Rect::from_center_size(
                egui::pos2(vol_rect.min.x - 6.0 - mute_btn_sz * 0.5, center_y),
                egui::vec2(mute_btn_sz, mute_btn_sz),
            ));

            let mute_resp = ui.interact(
                mute_rect,
                ui.id().with("player_mute_btn"),
                egui::Sense::click(),
            );
            if mute_resp.hovered() {
                ui.painter()
                    .rect_filled(mute_rect, egui::Rounding::same(5.0), p.bg_hover);
            }
            paint_speaker_icon(
                ui.painter(),
                mute_rect.center(),
                new_volume,
                if new_volume <= 0.001 {
                    p.text_muted
                } else {
                    p.text_primary
                },
            );
            if mute_resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(if new_volume <= 0.001 {
                    "Unmute"
                } else {
                    "Mute"
                })
                .clicked()
            {
                if new_volume <= 0.001 {
                    new_volume = self.last_nonzero_volume.clamp(0.1, 1.5);
                } else {
                    self.last_nonzero_volume = new_volume;
                    new_volume = 0.0;
                }
                volume_changed = true;
                save_volume = true;
            }

            let vol_resp = ui.interact(
                vol_rect,
                ui.id().with("player_vol_slider"),
                egui::Sense::click_and_drag(),
            );
            let v_rail_h = if vol_resp.hovered() || vol_resp.dragged() {
                5.0
            } else {
                3.5
            };
            let v_bar = egui::Rect::from_center_size(
                vol_rect.center(),
                egui::vec2(vol_rect.width(), v_rail_h),
            );
            if vol_resp.clicked() || vol_resp.dragged() {
                if let Some(pos) = vol_resp.interact_pointer_pos() {
                    let nf = ((pos.x - v_bar.left()) / v_bar.width().max(1.0)).clamp(0.0, 1.0);
                    new_volume = nf * 1.5;
                    volume_changed = true;
                }
            }
            if vol_resp.drag_stopped() {
                save_volume = true;
            }

            let boost_col = egui::Color32::from_rgb(255, 149, 0);
            let active_vol_col = if new_volume > 1.01 {
                boost_col
            } else {
                p.accent
            };
            let v_frac = (new_volume / 1.5).clamp(0.0, 1.0);
            ui.painter()
                .rect_filled(v_bar, egui::Rounding::same(v_rail_h * 0.5), p.divider);
            let unity_x = (v_bar.left() + v_bar.width() * (1.0 / 1.5)).round();
            ui.painter().line_segment(
                [
                    egui::pos2(unity_x, v_bar.top() - 2.5),
                    egui::pos2(unity_x, v_bar.bottom() + 2.5),
                ],
                egui::Stroke::new(1.0_f32, p.text_muted),
            );
            if v_frac > 0.0 {
                let v_fill = egui::Rect::from_min_size(
                    v_bar.min,
                    egui::vec2((v_bar.width() * v_frac).max(v_rail_h), v_rail_h),
                );
                ui.painter()
                    .rect_filled(v_fill, egui::Rounding::same(v_rail_h * 0.5), active_vol_col);
            }
            let v_thumb_r = if vol_resp.hovered() || vol_resp.dragged() {
                5.5
            } else {
                4.5
            };
            let v_thumb_pos = egui::pos2(v_bar.left() + v_bar.width() * v_frac, v_bar.center().y);
            ui.painter()
                .circle_filled(v_thumb_pos, v_thumb_r, egui::Color32::WHITE);
            ui.painter().circle_stroke(
                v_thumb_pos,
                v_thumb_r,
                egui::Stroke::new(1.4_f32, active_vol_col),
            );
            let _ = vol_resp.on_hover_cursor(egui::CursorIcon::PointingHand);

            ui.painter().text(
                egui::pos2(vol_pct_rect.max.x, center_y),
                egui::Align2::RIGHT_CENTER,
                format!("{:.0}%", new_volume * 100.0),
                egui::FontId::monospace(10.5),
                if new_volume > 1.01 {
                    boost_col
                } else {
                    p.text_muted
                },
            );
        });

        ui.add_space(14.0);

        ui.horizontal(|ui| {
            ui.add_space(2.0);
            ui.label(
                egui::RichText::new(format!("File WAV ({track_count})"))
                    .size(12.5)
                    .strong()
                    .color(p.text_primary),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("Folder")
                                .size(11.5)
                                .color(p.text_primary),
                        )
                        .fill(p.bg_control)
                        .stroke(egui::Stroke::new(1.0_f32, p.divider))
                        .rounding(egui::Rounding::same(6.0))
                        .min_size(egui::vec2(58.0, 24.0)),
                    )
                    .clicked()
                {
                    open_folder = true;
                }
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("Refresh")
                                .size(11.5)
                                .color(p.text_primary),
                        )
                        .fill(p.bg_control)
                        .stroke(egui::Stroke::new(1.0_f32, p.divider))
                        .rounding(egui::Rounding::same(6.0))
                        .min_size(egui::vec2(62.0, 24.0)),
                    )
                    .clicked()
                {
                    refresh_now = true;
                }
            });
        });
        ui.add_space(4.0);

        let list_max_h = (ui.available_height() - 48.0).clamp(160.0, 420.0);
        egui::Frame::none()
            .fill(p.bg_card)
            .rounding(egui::Rounding::same(8.0))
            .stroke(egui::Stroke::new(1.0_f32, p.divider))
            .inner_margin(egui::Margin::symmetric(8.0, 8.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if self.local_wavs.is_empty() {
                    let (empty_rect, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 96.0),
                        egui::Sense::hover(),
                    );
                    ui.painter().text(
                        empty_rect.center() + egui::vec2(0.0, -8.0),
                        egui::Align2::CENTER_CENTER,
                        "Belum ada file WAV di folder output.",
                        egui::FontId::proportional(13.0),
                        p.text_primary,
                    );
                    ui.painter().text(
                        empty_rect.center() + egui::vec2(0.0, 11.0),
                        egui::Align2::CENTER_CENTER,
                        "Render naskah di tab Studio atau buka folder output.",
                        egui::FontId::proportional(11.5),
                        p.text_muted,
                    );
                } else {
                    let anim_time = ui.input(|i| i.time);
                    egui::ScrollArea::vertical()
                        .id_salt("player_wav_list")
                        .max_height(list_max_h)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            for (idx, path) in self.local_wavs.iter().enumerate() {
                                if idx > 0 {
                                    card_divider(ui, p);
                                }
                                let stem = Path::new(path)
                                    .file_stem()
                                    .map(|part| part.to_string_lossy().to_string())
                                    .unwrap_or_else(|| path.clone());
                                let meta = wav_meta_for(&self.wav_meta, path);
                                let voice_label = self
                                    .history
                                    .iter()
                                    .find(|h| paths_match(&h.path, path))
                                    .map(|h| h.voice_label.as_str());
                                let selected = active_path
                                    .as_deref()
                                    .is_some_and(|ap| paths_match(ap, path));
                                let (rect, resp) = ui.allocate_exact_size(
                                    egui::vec2(ui.available_width(), 44.0),
                                    egui::Sense::click(),
                                );
                                let snapped = snap_rect(rect);

                                if selected {
                                    ui.painter().rect_filled(
                                        snapped.shrink2(egui::vec2(0.0, 2.0)),
                                        egui::Rounding::same(6.0),
                                        egui::Color32::from_rgba_unmultiplied(
                                            p.accent.r(),
                                            p.accent.g(),
                                            p.accent.b(),
                                            if p.is_dark { 36 } else { 24 },
                                        ),
                                    );
                                    let bar_r = egui::Rect::from_min_max(
                                        egui::pos2(snapped.min.x + 2.0, snapped.min.y + 10.0),
                                        egui::pos2(snapped.min.x + 5.0, snapped.max.y - 10.0),
                                    );
                                    ui.painter().rect_filled(
                                        bar_r,
                                        egui::Rounding::same(1.5),
                                        p.accent,
                                    );
                                } else if resp.hovered() {
                                    ui.painter().rect_filled(
                                        snapped.shrink2(egui::vec2(0.0, 2.0)),
                                        egui::Rounding::same(6.0),
                                        p.bg_hover,
                                    );
                                }

                                let slot_c =
                                    egui::pos2(snapped.min.x + 20.0, snapped.center().y.round());
                                if selected && is_playing && !is_paused {
                                    paint_eq_bars(
                                        ui.painter(),
                                        slot_c,
                                        3,
                                        2.2,
                                        2.0,
                                        12.0,
                                        true,
                                        anim_time,
                                        p.accent,
                                    );
                                } else if selected && is_paused {
                                    paint_transport_icon(
                                        ui.painter(),
                                        slot_c,
                                        TransportIcon::Pause,
                                        0.85,
                                        p.accent,
                                    );
                                } else if resp.hovered() || selected {
                                    paint_transport_icon(
                                        ui.painter(),
                                        slot_c,
                                        TransportIcon::Play,
                                        0.85,
                                        if selected { p.accent } else { p.text_primary },
                                    );
                                } else {
                                    ui.painter().text(
                                        slot_c,
                                        egui::Align2::CENTER_CENTER,
                                        format!("{:02}", idx + 1),
                                        egui::FontId::monospace(11.0),
                                        p.text_muted,
                                    );
                                }

                                let dur_str = meta
                                    .filter(|m| m.duration_sec > 0.0)
                                    .map(|m| format_time(m.duration_sec))
                                    .unwrap_or_else(|| "--:--".to_string());
                                ui.painter().text(
                                    egui::pos2(snapped.max.x - 10.0, snapped.center().y.round()),
                                    egui::Align2::RIGHT_CENTER,
                                    dur_str,
                                    egui::FontId::monospace(11.0),
                                    if selected {
                                        p.text_primary
                                    } else {
                                        p.text_muted
                                    },
                                );

                                let text_clip = egui::Rect::from_min_max(
                                    egui::pos2(snapped.min.x + 38.0, snapped.min.y),
                                    egui::pos2(
                                        (snapped.max.x - 56.0).max(snapped.min.x + 60.0),
                                        snapped.max.y,
                                    ),
                                );
                                let mut sub_parts = Vec::with_capacity(3);
                                if let Some(vl) = voice_label {
                                    sub_parts.push(vl.to_string());
                                }
                                if let Some(m) = meta {
                                    if m.sample_rate > 0 {
                                        sub_parts.push(format!(
                                            "{:.1} kHz",
                                            m.sample_rate as f32 / 1000.0
                                        ));
                                    }
                                    if m.size_bytes > 0 {
                                        sub_parts.push(format_file_size(m.size_bytes));
                                    }
                                }
                                let sub_text = if sub_parts.is_empty() {
                                    "WAV".to_string()
                                } else {
                                    sub_parts.join(" • ")
                                };
                                let cp = ui.painter().with_clip_rect(text_clip);
                                cp.text(
                                    egui::pos2(
                                        text_clip.min.x,
                                        (snapped.center().y - 7.5).round(),
                                    ),
                                    egui::Align2::LEFT_CENTER,
                                    &stem,
                                    egui::FontId::proportional(12.5),
                                    if selected { p.accent } else { p.text_primary },
                                );
                                cp.text(
                                    egui::pos2(
                                        text_clip.min.x,
                                        (snapped.center().y + 8.5).round(),
                                    ),
                                    egui::Align2::LEFT_CENTER,
                                    &sub_text,
                                    egui::FontId::monospace(10.5),
                                    p.text_muted,
                                );

                                if resp
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .on_hover_text(path.trim_start_matches(r"\\?\"))
                                    .clicked()
                                {
                                    if selected && is_playing {
                                        toggle_pause = true;
                                    } else {
                                        requested_play = Some(path.clone());
                                    }
                                }
                            }
                        });
                }
            });

        if volume_changed {
            self.volume = new_volume.clamp(0.0, 1.5);
            if self.volume > 0.001 {
                self.last_nonzero_volume = self.volume;
            }
            if let Some(sink) = &self.sink {
                sink.set_volume(self.volume);
            }
        }
        if save_volume {
            self.save_settings();
        }
        if open_folder {
            open_in_file_manager(&self.output_dir);
        }
        if refresh_now {
            self.refresh_player_library();
        }
        if stop_now {
            self.stop_playback();
        }
        if toggle_pause {
            self.toggle_pause();
        }
        if let Some(seconds) = requested_seek {
            if is_playing {
                if let Some(sink) = &self.sink {
                    if sink.try_seek(Duration::from_secs_f32(seconds)).is_ok() {
                        self.play_accum_sec = seconds;
                        self.play_started = if !is_paused {
                            Some(Instant::now())
                        } else {
                            None
                        };
                    }
                }
            } else if let Some(path) = active_path.clone() {
                self.play_file(&path);
                if let Some(sink) = &self.sink {
                    if sink.try_seek(Duration::from_secs_f32(seconds)).is_ok() {
                        self.play_accum_sec = seconds;
                        self.play_started = Some(Instant::now());
                    }
                }
            }
        }
        if move_track != 0 && !self.local_wavs.is_empty() {
            let current = active_idx.unwrap_or(0);
            let next =
                (current as isize + move_track).rem_euclid(self.local_wavs.len() as isize) as usize;
            requested_play = Some(self.local_wavs[next].clone());
        }
        if let Some(path) = requested_play {
            self.play_file(&path);
        }
    }

    fn draw_last_output_card(&mut self, ui: &mut egui::Ui, last: &str, p: Palette) {
        section_title(ui, "Hasil Terakhir", p);
        card_frame(ui, p, |ui| {
            card_row(ui, "File Aktif", Some(last), p, |ui| {
                if ui.button("Stop").clicked() {
                    self.stop_playback();
                }
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new("Play").color(egui::Color32::WHITE))
                            .fill(p.accent)
                            .stroke(egui::Stroke::NONE)
                            .rounding(egui::Rounding::same(6.0)),
                    )
                    .clicked()
                {
                    self.play_file(last);
                }
            });
            card_divider(ui, p);
            card_row(ui, "Ganti Nama", Some("Ubah nama file di disk"), p, |ui| {
                if ui.button("Rename").clicked() {
                    self.rename_file(last);
                }
                ui.add(egui::TextEdit::singleline(&mut self.rename_buffer).desired_width(155.0));
            });
        });
    }

    fn draw_engine_page(&mut self, ui: &mut egui::Ui, p: Palette) {
        let model_ok = Path::new(&self.model_path).exists();
        let voices_ok = Path::new(&self.voices_path).exists();
        let dll_ok = Self::onnx_dll_exists();
        let missing = self.missing_asset_count();
        let mut save_needed = false;

        section_title(ui, "Asset Lokal", p);
        let banner_size = egui::vec2(ui.available_width(), 34.0);
        let (banner_rect, _) = ui.allocate_exact_size(banner_size, egui::Sense::hover());
        let banner_rect = snap_rect(banner_rect);
        let (banner_bg, status_text, status_color) = if missing > 0 {
            (
                egui::Color32::from_rgb(255, 69, 58).linear_multiply(0.12),
                "Asset Belum Lengkap",
                egui::Color32::from_rgb(255, 69, 58),
            )
        } else {
            (
                egui::Color32::from_rgb(48, 209, 88).linear_multiply(0.12),
                "Semua asset utama siap digunakan",
                egui::Color32::from_rgb(48, 209, 88),
            )
        };
        ui.painter()
            .rect_filled(banner_rect, egui::Rounding::same(7.0), banner_bg);
        let text_pos = egui::pos2(banner_rect.min.x + 10.0, banner_rect.center().y.round());
        ui.painter().text(
            text_pos,
            egui::Align2::LEFT_CENTER,
            status_text,
            egui::FontId::proportional(12.5),
            p.text_primary,
        );
        let badge_center = egui::pos2(banner_rect.max.x - 15.0, banner_rect.center().y.round());
        if missing > 0 {
            ui.painter().circle_filled(badge_center, 9.0, status_color);
            ui.painter().text(
                badge_center,
                egui::Align2::CENTER_CENTER,
                missing.to_string(),
                egui::FontId::proportional(10.0),
                egui::Color32::WHITE,
            );
        } else {
            ui.painter().circle_filled(badge_center, 5.0, status_color);
        }
        ui.add_space(8.0);

        card_frame(ui, p, |ui| {
            card_row(
                ui,
                "Model ONNX",
                Some(if model_ok {
                    "Ditemukan"
                } else {
                    "File tidak ditemukan"
                }),
                p,
                |ui| {
                    if ui.button("Browse").clicked() {
                        if let Some(f) = rfd::FileDialog::new()
                            .add_filter("ONNX Model", &["onnx"])
                            .pick_file()
                        {
                            self.model_path = f.to_string_lossy().to_string();
                            save_needed = true;
                        }
                    }
                    status_dot(ui, model_ok);
                    let r = ui
                        .add(egui::TextEdit::singleline(&mut self.model_path).desired_width(180.0));
                    if r.lost_focus() {
                        save_needed = true;
                    }
                },
            );
            card_divider(ui, p);
            card_row(
                ui,
                "Voices Binary",
                Some(if voices_ok {
                    "Ditemukan"
                } else {
                    "File tidak ditemukan"
                }),
                p,
                |ui| {
                    if ui.button("Browse").clicked() {
                        if let Some(f) = rfd::FileDialog::new()
                            .add_filter("Voice Embedding", &["bin"])
                            .pick_file()
                        {
                            self.voices_path = f.to_string_lossy().to_string();
                            save_needed = true;
                        }
                    }
                    status_dot(ui, voices_ok);
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut self.voices_path).desired_width(180.0),
                    );
                    if r.lost_focus() {
                        save_needed = true;
                    }
                },
            );
            card_divider(ui, p);
            card_row(
                ui,
                "onnxruntime.dll",
                Some(if dll_ok {
                    "Ditemukan di folder aplikasi"
                } else {
                    "Letakkan di sebelah .exe"
                }),
                p,
                |ui| {
                    status_dot(ui, dll_ok);
                },
            );
            card_divider(ui, p);
            let espeak_copy = self.espeak_status.clone();
            card_row(ui, "espeak-ng", Some(&espeak_copy), p, |ui| {
                if ui.button("Cek Versi").clicked() {
                    self.check_espeak();
                }
            });
        });

        if save_needed {
            self.save_settings();
        }
    }

    fn draw_appearance_page(&mut self, ui: &mut egui::Ui, p: Palette) {
        let mut save_needed = false;

        section_title(ui, "Appearance", p);
        card_frame(ui, p, |ui| {
            card_row_sized(ui, "Appearance", None, 58.0, p, |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for mode in ThemeMode::ALL.iter().rev() {
                    let selected = self.theme_mode == *mode;
                    if draw_theme_tile(ui, *mode, selected, p).clicked() {
                        self.theme_mode = *mode;
                        save_needed = true;
                    }
                }
            });

            card_divider(ui, p);

            card_row_sized(
                ui,
                "Surface Style",
                Some("Tampilan card & panel"),
                58.0,
                p,
                |ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    for s in [SurfaceStyle::Tinted, SurfaceStyle::Standard] {
                        let selected = self.surface_style == s;
                        if draw_surface_tile(ui, s, selected, p).clicked() {
                            self.surface_style = s;
                            save_needed = true;
                        }
                    }
                },
            );
        });

        ui.add_space(14.0);
        section_title(ui, "Theme", p);
        card_frame(ui, p, |ui| {
            card_row_sized(ui, "Color", None, 44.0, p, |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (i, opt) in ACCENTS.iter().enumerate().rev() {
                    let selected = self.accent_idx == i;
                    let (slot, resp) =
                        ui.allocate_exact_size(egui::vec2(28.0, 42.0), egui::Sense::click());
                    let c = snap_pos(egui::pos2(slot.center().x, slot.min.y + 13.0));
                    if selected {
                        ui.painter().circle_stroke(
                            c,
                            10.5,
                            egui::Stroke::new(1.5_f32, lighten_color(opt.color, 35)),
                        );
                    }
                    ui.painter().circle_filled(c, 8.0, opt.color);
                    if selected {
                        ui.painter().text(
                            egui::pos2(slot.center().x.round(), (slot.max.y - 6.0).round()),
                            egui::Align2::CENTER_CENTER,
                            opt.name,
                            egui::FontId::proportional(9.5),
                            p.text_muted,
                        );
                    }
                    if resp.clicked() {
                        self.accent_idx = i;
                        save_needed = true;
                    }
                }
            });

            card_divider(ui, p);

            card_row(
                ui,
                "Text highlight color",
                Some("Warna seleksi teks editor"),
                p,
                |ui| {
                    let cur_name = HIGHLIGHTS[self.highlight_idx].name;
                    let cur_col = HIGHLIGHTS[self.highlight_idx].color.unwrap_or(p.accent);
                    egui::ComboBox::from_id_salt("highlight_combo")
                        .selected_text(cur_name)
                        .width(135.0)
                        .show_ui(ui, |ui| {
                            for (i, opt) in HIGHLIGHTS.iter().enumerate() {
                                if ui
                                    .selectable_value(&mut self.highlight_idx, i, opt.name)
                                    .changed()
                                {
                                    save_needed = true;
                                }
                            }
                        });
                    let (dot_rect, _) =
                        ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                    ui.painter()
                        .circle_filled(snap_pos(dot_rect.center()), 5.5, cur_col);
                },
            );

            card_divider(ui, p);

            card_row(ui, "Icon style", Some("Gaya ikon sidebar kanan"), p, |ui| {
                for style in IconStyle::ALL.iter().rev() {
                    let active = self.icon_style == *style;
                    let fill = if active { p.accent } else { p.bg_control };
                    let fg = if active {
                        egui::Color32::WHITE
                    } else {
                        p.text_primary
                    };
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(style.label()).size(11.5).color(fg),
                            )
                            .fill(fill)
                            .stroke(if active {
                                egui::Stroke::NONE
                            } else {
                                egui::Stroke::new(1.0_f32, p.divider)
                            })
                            .rounding(egui::Rounding::same(6.0)),
                        )
                        .clicked()
                    {
                        self.icon_style = *style;
                        save_needed = true;
                    }
                }
            });
        });

        ui.add_space(14.0);
        section_title(ui, "Editor", p);
        card_frame(ui, p, |ui| {
            card_row(
                ui,
                "Font Editor Naskah",
                Some("Gaya tipografi tab Studio"),
                p,
                |ui| {
                    if radio_option(ui, "Proportional", !self.editor_mono, p) {
                        self.editor_mono = false;
                        save_needed = true;
                    }
                    ui.add_space(6.0);
                    if radio_option(ui, "Monospace", self.editor_mono, p) {
                        self.editor_mono = true;
                        save_needed = true;
                    }
                },
            );
            card_divider(ui, p);
            card_row(ui, "Ukuran Font", Some("Ukuran teks naskah"), p, |ui| {
                slider_value_label(ui, &format!("{:.0} px", self.editor_font_size), p);
                let r = add_stable_slider(
                    ui,
                    egui::Slider::new(&mut self.editor_font_size, 11.5..=18.0).show_value(false),
                );
                paint_slider_thumb(ui, &r, (self.editor_font_size - 11.5) / 6.5, p);
                if r.drag_stopped() {
                    save_needed = true;
                }
            });
        });

        if save_needed {
            self.save_settings();
        }
    }
}

impl eframe::App for KokoroApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let bg = self.palette().bg_window;
        [
            bg.r() as f32 / 255.0,
            bg.g() as f32 / 255.0,
            bg.b() as f32 / 255.0,
            1.0,
        ]
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if self.transition_tab != self.active_tab {
            self.transition_tab = self.active_tab;
            self.tab_transition_started = Some(Instant::now());
        }

        #[cfg(windows)]
        if !self.taskbar_icon_set {
            self.taskbar_icon_set = set_windows_taskbar_icon(frame);
        }

        if self.system_dark.is_none() {
            self.system_dark = Some(ctx.style().visuals.dark_mode);
        }
        if !self.espeak_checked_once {
            self.check_espeak();
        }

        let sys_dark = self.system_dark.unwrap_or(true);
        let sig = (
            self.theme_mode.id(),
            self.accent_idx,
            self.surface_style.id(),
            self.icon_style.id(),
            self.highlight_idx,
            sys_dark,
        );
        if self.applied_theme_sig != Some(sig) {
            Self::apply_theme(ctx, self.palette());
            self.applied_theme_sig = Some(sig);
        }

        self.poll_events();
        if self.is_rendering || (self.is_playing_active() && !self.is_playback_paused()) {
            ctx.request_repaint();
        }

        let p = self.palette();

        egui::SidePanel::right("nav_sidebar")
            .resizable(false)
            .exact_width(248.0)
            .show_separator_line(true)
            .frame(
                egui::Frame::none()
                    .fill(p.bg_sidebar)
                    .inner_margin(egui::Margin::symmetric(14.0, 14.0)),
            )
            .show(ctx, |ui| {
                self.draw_sidebar(ui, p);
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(p.bg_window)
                    .inner_margin(egui::Margin {
                        left: 20.0,
                        right: 20.0,
                        top: 0.0,
                        bottom: 8.0,
                    }),
            )
            .show(ctx, |ui| {
                let panel_rect = ui.available_rect_before_wrap();
                const HEADER_HEIGHT: f32 = 54.0;

                let transition_progress = self
                    .tab_transition_started
                    .map(|started| (started.elapsed().as_secs_f32() / 0.16).clamp(0.0, 1.0));
                if transition_progress.is_some_and(|progress| progress >= 1.0) {
                    self.tab_transition_started = None;
                }
                let slide_x = transition_progress
                    .filter(|progress| *progress < 1.0)
                    .map(|progress| 10.0 * (1.0 - progress).powi(3))
                    .unwrap_or(0.0);
                if self.tab_transition_started.is_some() {
                    ctx.request_repaint();
                }

                egui::ScrollArea::vertical()
                    .id_salt(("main_scroll", self.active_tab.id()))
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add_space(HEADER_HEIGHT);
                        let content_rect = ui.available_rect_before_wrap();
                        let layout = *ui.layout();
                        ui.allocate_new_ui(
                            egui::UiBuilder::new()
                                .max_rect(content_rect.translate(egui::vec2(slide_x, 0.0)))
                                .layout(layout),
                            |ui| {
                                match self.active_tab {
                                    Tab::Studio => self.draw_studio_page(ui, p),
                                    Tab::Voices => self.draw_voices_page(ui, p),
                                    Tab::Prosody => self.draw_prosody_page(ui, p),
                                    Tab::Output => self.draw_output_page(ui, p),
                                    Tab::Player => self.draw_player_page(ui, p),
                                    Tab::Engine => self.draw_engine_page(ui, p),
                                    Tab::Appearance => self.draw_appearance_page(ui, p),
                                }
                                ui.add_space(28.0);
                            },
                        );
                    });

                let header_rect = egui::Rect::from_min_max(
                    egui::pos2(panel_rect.min.x - 20.0, panel_rect.min.y),
                    egui::pos2(panel_rect.max.x + 20.0, panel_rect.min.y + HEADER_HEIGHT),
                );
                let mut header_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(header_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                header_ui.set_clip_rect(header_rect);
                add_header_blur(
                    &header_ui,
                    header_rect,
                    self.blur_resources.clone(),
                    [
                        p.bg_window.r() as f32 / 255.0,
                        p.bg_window.g() as f32 / 255.0,
                        p.bg_window.b() as f32 / 255.0,
                        0.16,
                    ],
                );
                self.draw_header(&mut header_ui, p);
            });
    }
}

fn load_app_icon() -> Option<egui::IconData> {
    const ICON_BYTES: &[u8] = include_bytes!("../assets/app.ico");
    decode_ico(ICON_BYTES)
}

struct BlurResources {
    program: glow::NativeProgram,
    texture: glow::NativeTexture,
    vertex_array: glow::NativeVertexArray,
}

fn add_header_blur(
    ui: &egui::Ui,
    rect: egui::Rect,
    resources: Arc<Mutex<Option<BlurResources>>>,
    tint: [f32; 4],
) {
    let callback = egui_glow::CallbackFn::new(move |info, painter| {
        let gl = painter.gl();
        let Ok(mut cached) = resources.lock() else {
            return;
        };
        if cached.is_none() {
            *cached = create_blur_resources(gl).ok();
        }
        if let Some(resources) = cached.as_ref() {
            paint_header_blur(gl, info, resources, tint);
        }
    });
    ui.painter().add(egui::Shape::Callback(egui::PaintCallback {
        rect,
        callback: Arc::new(callback),
    }));
}

fn create_blur_resources(gl: &glow::Context) -> Result<BlurResources, String> {
    use glow::HasContext;

    let vertex = unsafe { gl.create_shader(glow::VERTEX_SHADER)? };
    let fragment = unsafe { gl.create_shader(glow::FRAGMENT_SHADER)? };
    unsafe {
        gl.shader_source(
            vertex,
            r#"#version 330 core
out vec2 uv;
void main() {
    vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
    uv = p * 0.5;
    gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}"#,
        );
        gl.compile_shader(vertex);
        if !gl.get_shader_compile_status(vertex) {
            let message = gl.get_shader_info_log(vertex);
            gl.delete_shader(vertex);
            gl.delete_shader(fragment);
            return Err(message);
        }

        gl.shader_source(
            fragment,
            r#"#version 330 core
in vec2 uv;
out vec4 output_color;
uniform sampler2D source_texture;
uniform vec2 texel_size;
uniform vec4 tint;
void main() {
    float weights[5] = float[5](0.06136, 0.24477, 0.38774, 0.24477, 0.06136);
    vec2 step_size = texel_size * 2.4;
    vec3 blurred = vec3(0.0);
    for (int y = -2; y <= 2; ++y) {
        for (int x = -2; x <= 2; ++x) {
            float weight = weights[x + 2] * weights[y + 2];
            blurred += texture(source_texture, uv + vec2(float(x), float(y)) * step_size).rgb * weight;
        }
    }
    float luminance = dot(blurred, vec3(0.2126, 0.7152, 0.0722));
    vec3 glass = mix(vec3(luminance), blurred, 1.08);
    glass = mix(glass, tint.rgb, tint.a);
    float top_glint = (1.0 - smoothstep(0.0, texel_size.y * 2.0, 1.0 - uv.y)) * 0.08;
    float lower_glint = (1.0 - smoothstep(0.0, texel_size.y * 1.5, uv.y)) * 0.035;
    glass += vec3(top_glint + lower_glint);
    output_color = vec4(clamp(glass, 0.0, 1.0), 1.0);
}"#,
        );
        gl.compile_shader(fragment);
        if !gl.get_shader_compile_status(fragment) {
            let message = gl.get_shader_info_log(fragment);
            gl.delete_shader(vertex);
            gl.delete_shader(fragment);
            return Err(message);
        }

        let program = gl.create_program()?;
        gl.attach_shader(program, vertex);
        gl.attach_shader(program, fragment);
        gl.link_program(program);
        gl.delete_shader(vertex);
        gl.delete_shader(fragment);
        if !gl.get_program_link_status(program) {
            let message = gl.get_program_info_log(program);
            gl.delete_program(program);
            return Err(message);
        }

        let texture = gl.create_texture()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MIN_FILTER,
            glow::LINEAR as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MAG_FILTER,
            glow::LINEAR as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_WRAP_S,
            glow::CLAMP_TO_EDGE as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_WRAP_T,
            glow::CLAMP_TO_EDGE as i32,
        );
        let vertex_array = gl.create_vertex_array()?;
        gl.bind_texture(glow::TEXTURE_2D, None);
        gl.bind_vertex_array(None);
        Ok(BlurResources {
            program,
            texture,
            vertex_array,
        })
    }
}

fn paint_header_blur(
    gl: &glow::Context,
    info: egui::PaintCallbackInfo,
    resources: &BlurResources,
    tint: [f32; 4],
) {
    use glow::HasContext;

    let viewport = info.viewport_in_pixels();
    let width = viewport.width_px.max(1);
    let height = viewport.height_px.max(1);
    unsafe {
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, Some(resources.texture));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA as i32,
            width,
            height,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            None,
        );
        gl.copy_tex_sub_image_2d(
            glow::TEXTURE_2D,
            0,
            0,
            0,
            viewport.left_px,
            viewport.from_bottom_px,
            width,
            height,
        );

        gl.use_program(Some(resources.program));
        gl.bind_vertex_array(Some(resources.vertex_array));
        gl.uniform_1_i32(
            gl.get_uniform_location(resources.program, "source_texture")
                .as_ref(),
            0,
        );
        gl.uniform_2_f32(
            gl.get_uniform_location(resources.program, "texel_size")
                .as_ref(),
            1.0 / width as f32,
            1.0 / height as f32,
        );
        gl.uniform_4_f32(
            gl.get_uniform_location(resources.program, "tint").as_ref(),
            tint[0],
            tint[1],
            tint[2],
            tint[3],
        );
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
        gl.bind_vertex_array(None);
        gl.use_program(None);
        gl.bind_texture(glow::TEXTURE_2D, None);
    }
}

fn decode_ico(bytes: &[u8]) -> Option<egui::IconData> {
    const PNG_SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if bytes.starts_with(PNG_SIG) {
        return eframe::icon_data::from_png_bytes(bytes).ok();
    }
    if bytes.len() < 6 {
        return None;
    }
    let reserved = u16::from_le_bytes([bytes[0], bytes[1]]);
    let img_type = u16::from_le_bytes([bytes[2], bytes[3]]);
    let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    if reserved != 0 || img_type != 1 || count == 0 {
        return None;
    }
    let dir_end = 6usize.checked_add(count.checked_mul(16)?)?;
    if bytes.len() < dir_end {
        return None;
    }

    let mut entries: Vec<(u32, bool, u16, &[u8])> = Vec::with_capacity(count);
    for i in 0..count {
        let base = 6 + i * 16;
        let w = if bytes[base] == 0 {
            256u32
        } else {
            bytes[base] as u32
        };
        let h = if bytes[base + 1] == 0 {
            256u32
        } else {
            bytes[base + 1] as u32
        };
        let bpp = u16::from_le_bytes([bytes[base + 6], bytes[base + 7]]);
        let size = u32::from_le_bytes([
            bytes[base + 8],
            bytes[base + 9],
            bytes[base + 10],
            bytes[base + 11],
        ]) as usize;
        let offset = u32::from_le_bytes([
            bytes[base + 12],
            bytes[base + 13],
            bytes[base + 14],
            bytes[base + 15],
        ]) as usize;
        let Some(end) = offset.checked_add(size) else {
            continue;
        };
        let Some(slice) = bytes.get(offset..end) else {
            continue;
        };
        let is_png = slice.starts_with(PNG_SIG);
        entries.push((w.max(h), is_png, bpp, slice));
    }

    entries.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then(b.2.cmp(&a.2)));
    for (_, is_png, _, slice) in entries {
        if is_png {
            if let Ok(icon) = eframe::icon_data::from_png_bytes(slice) {
                return Some(icon);
            }
        } else if let Some(icon) = decode_dib_to_icon(slice) {
            return Some(icon);
        }
    }
    None
}

fn decode_dib_to_icon(data: &[u8]) -> Option<egui::IconData> {
    if data.len() < 40 {
        return None;
    }
    let header_size = u32::from_le_bytes([data[0], data[1], data[2], data[3]]) as usize;
    if header_size < 40 || data.len() < header_size {
        return None;
    }
    let width = i32::from_le_bytes([data[4], data[5], data[6], data[7]]);
    let raw_height = i32::from_le_bytes([data[8], data[9], data[10], data[11]]);
    if width <= 0 || raw_height == 0 {
        return None;
    }
    let w = width as usize;
    let top_down = raw_height < 0;
    let h = (raw_height.unsigned_abs() / 2) as usize;
    if w == 0 || h == 0 || w > 1024 || h > 1024 {
        return None;
    }
    let bpp = u16::from_le_bytes([data[14], data[15]]);
    let compression = u32::from_le_bytes([data[16], data[17], data[18], data[19]]);
    if compression != 0 {
        return None;
    }
    let clr_used = u32::from_le_bytes([data[32], data[33], data[34], data[35]]) as usize;
    let palette_len = if clr_used > 0 {
        clr_used.checked_mul(4)?
    } else {
        0
    };
    let pixel_offset = header_size.checked_add(palette_len)?;
    let and_stride = w.checked_add(31)? / 32 * 4;
    let mut rgba = vec![0u8; w.checked_mul(h)?.checked_mul(4)?];

    match bpp {
        32 => {
            let xor_stride = w.checked_mul(4)?;
            let xor_size = xor_stride.checked_mul(h)?;
            let xor_end = pixel_offset.checked_add(xor_size)?;
            if data.len() < xor_end {
                return None;
            }
            let mut has_alpha = false;
            for y in 0..h {
                let src_row = if top_down { y } else { h - 1 - y };
                let row_off = pixel_offset + src_row * xor_stride;
                for x in 0..w {
                    let s = row_off + x * 4;
                    let d = (y * w + x) * 4;
                    let a = data[s + 3];
                    if a != 0 {
                        has_alpha = true;
                    }
                    rgba[d] = data[s + 2];
                    rgba[d + 1] = data[s + 1];
                    rgba[d + 2] = data[s];
                    rgba[d + 3] = a;
                }
            }
            if !has_alpha {
                apply_and_mask(&mut rgba, data, xor_end, and_stride, w, h, top_down);
            }
            Some(egui::IconData {
                rgba,
                width: w as u32,
                height: h as u32,
            })
        }
        24 => {
            let xor_stride = (w.checked_mul(3)?.checked_add(3)? / 4) * 4;
            let xor_size = xor_stride.checked_mul(h)?;
            let xor_end = pixel_offset.checked_add(xor_size)?;
            if data.len() < xor_end {
                return None;
            }
            for y in 0..h {
                let src_row = if top_down { y } else { h - 1 - y };
                let row_off = pixel_offset + src_row * xor_stride;
                for x in 0..w {
                    let s = row_off + x * 3;
                    let d = (y * w + x) * 4;
                    rgba[d] = data[s + 2];
                    rgba[d + 1] = data[s + 1];
                    rgba[d + 2] = data[s];
                    rgba[d + 3] = 255;
                }
            }
            apply_and_mask(&mut rgba, data, xor_end, and_stride, w, h, top_down);
            Some(egui::IconData {
                rgba,
                width: w as u32,
                height: h as u32,
            })
        }
        _ => None,
    }
}

fn apply_and_mask(
    rgba: &mut [u8],
    data: &[u8],
    mask_offset: usize,
    and_stride: usize,
    w: usize,
    h: usize,
    top_down: bool,
) {
    let Some(mask_end) = mask_offset.checked_add(and_stride.saturating_mul(h)) else {
        for px in rgba.chunks_exact_mut(4) {
            px[3] = 255;
        }
        return;
    };
    if data.len() < mask_end {
        for px in rgba.chunks_exact_mut(4) {
            px[3] = 255;
        }
        return;
    }
    for y in 0..h {
        let src_row = if top_down { y } else { h - 1 - y };
        let row_off = mask_offset + src_row * and_stride;
        for x in 0..w {
            let mask_byte = data[row_off + x / 8];
            let transparent = ((mask_byte >> (7 - (x % 8))) & 1) != 0;
            rgba[(y * w + x) * 4 + 3] = if transparent { 0 } else { 255 };
        }
    }
}

fn snap_pos(pos: egui::Pos2) -> egui::Pos2 {
    egui::pos2(pos.x.round(), pos.y.round())
}

fn snap_rect(r: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_max(
        egui::pos2(r.min.x.round(), r.min.y.round()),
        egui::pos2(r.max.x.round(), r.max.y.round()),
    )
}

fn count_chunks(text: &str) -> usize {
    text.split(|c| "\n.!?;:,".contains(c))
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .count()
}

fn estimated_punctuation_pause_ms(punctuation: char, base_ms: u32) -> u32 {
    match punctuation {
        ',' => (base_ms / 3).max(80),
        ';' => base_ms.saturating_add((base_ms / 3).max(100)),
        ':' => base_ms.saturating_add((base_ms / 5).max(60)),
        '!' => base_ms.saturating_add((base_ms / 2).max(140)),
        '?' => base_ms.saturating_add((base_ms / 2).max(160)),
        _ => base_ms,
    }
}

fn estimate_duration_sec(words: usize, text: &str, speed: f32, base_pause_ms: u32) -> f32 {
    if words == 0 {
        return 0.0;
    }
    let wps = 2.55 * speed.max(0.5);
    let speech = words as f32 / wps;
    let pauses = text
        .chars()
        .filter(|ch| "\n.!?;:,".contains(*ch))
        .take(count_chunks(text).saturating_sub(1))
        .map(|ch| estimated_punctuation_pause_ms(ch, base_pause_ms))
        .sum::<u32>() as f32
        / 1000.0;
    speech + pauses
}

fn find_local_wavs(output_dir: &str) -> Vec<String> {
    let mut directories = vec![
        PathBuf::from(output_dir),
        PathBuf::from(default_output_dir()),
    ];
    directories.dedup();
    let mut seen = HashSet::new();
    let mut files = Vec::new();

    for directory in directories {
        let Ok(entries) = fs::read_dir(directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file()
                || !path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("wav"))
            {
                continue;
            }
            let canonical = path.canonicalize().unwrap_or(path);
            if !seen.insert(canonical.clone()) {
                continue;
            }
            let modified = fs::metadata(&canonical)
                .and_then(|metadata| metadata.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            files.push((modified, canonical.to_string_lossy().into_owned()));
        }
    }

    files.sort_by(|left, right| right.0.cmp(&left.0));
    files.into_iter().map(|(_, path)| path).collect()
}

fn format_time(seconds: f32) -> String {
    let seconds = seconds.max(0.0) as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn read_wav_meta(path: &str) -> WavMeta {
    let size_bytes = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let (duration_sec, sample_rate, channels) = WavReader::open(path)
        .ok()
        .map(|r| {
            let spec = r.spec();
            let dur = r.duration() as f32 / spec.sample_rate.max(1) as f32;
            (dur, spec.sample_rate, spec.channels)
        })
        .unwrap_or((0.0, 0, 0));
    WavMeta {
        duration_sec,
        sample_rate,
        channels,
        size_bytes,
    }
}

fn paths_match(a: &str, b: &str) -> bool {
    let na = a.trim_start_matches(r"\\?\");
    let nb = b.trim_start_matches(r"\\?\");
    #[cfg(windows)]
    {
        na.eq_ignore_ascii_case(nb)
    }
    #[cfg(not(windows))]
    {
        na == nb
    }
}

fn wav_meta_for<'a>(cache: &'a HashMap<String, WavMeta>, path: &str) -> Option<&'a WavMeta> {
    cache
        .get(path)
        .or_else(|| cache.iter().find(|(k, _)| paths_match(k, path)).map(|(_, v)| v))
}

fn format_file_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{} B", bytes)
    }
}

fn contrast_on(bg: egui::Color32) -> egui::Color32 {
    let lum = 0.2126 * bg.r() as f32 + 0.7152 * bg.g() as f32 + 0.0722 * bg.b() as f32;
    if lum > 170.0 {
        egui::Color32::from_rgb(20, 22, 26)
    } else {
        egui::Color32::WHITE
    }
}

#[derive(Clone, Copy)]
enum TransportIcon {
    Play,
    Pause,
    Prev,
    Next,
    Stop,
}

fn paint_transport_icon(
    painter: &egui::Painter,
    center: egui::Pos2,
    icon: TransportIcon,
    scale: f32,
    color: egui::Color32,
) {
    let c = snap_pos(center);
    let s = scale;
    match icon {
        TransportIcon::Play => {
            let pts = vec![
                c + egui::vec2(-3.2 * s, -5.0 * s),
                c + egui::vec2(5.0 * s, 0.0),
                c + egui::vec2(-3.2 * s, 5.0 * s),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, egui::Stroke::NONE));
        }
        TransportIcon::Pause => {
            let bar_w = 2.8 * s;
            let bar_h = 10.0 * s;
            let off = 2.7 * s;
            let r = egui::Rounding::same(0.9 * s);
            painter.rect_filled(
                egui::Rect::from_center_size(c + egui::vec2(-off, 0.0), egui::vec2(bar_w, bar_h)),
                r,
                color,
            );
            painter.rect_filled(
                egui::Rect::from_center_size(c + egui::vec2(off, 0.0), egui::vec2(bar_w, bar_h)),
                r,
                color,
            );
        }
        TransportIcon::Prev => {
            painter.rect_filled(
                egui::Rect::from_center_size(
                    c + egui::vec2(-4.4 * s, 0.0),
                    egui::vec2(1.8 * s, 9.2 * s),
                ),
                egui::Rounding::same(0.6 * s),
                color,
            );
            let pts = vec![
                c + egui::vec2(4.6 * s, -4.4 * s),
                c + egui::vec2(-2.6 * s, 0.0),
                c + egui::vec2(4.6 * s, 4.4 * s),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, egui::Stroke::NONE));
        }
        TransportIcon::Next => {
            let pts = vec![
                c + egui::vec2(-4.6 * s, -4.4 * s),
                c + egui::vec2(2.6 * s, 0.0),
                c + egui::vec2(-4.6 * s, 4.4 * s),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, egui::Stroke::NONE));
            painter.rect_filled(
                egui::Rect::from_center_size(
                    c + egui::vec2(4.4 * s, 0.0),
                    egui::vec2(1.8 * s, 9.2 * s),
                ),
                egui::Rounding::same(0.6 * s),
                color,
            );
        }
        TransportIcon::Stop => {
            painter.rect_filled(
                egui::Rect::from_center_size(c, egui::vec2(8.4 * s, 8.4 * s)),
                egui::Rounding::same(1.6 * s),
                color,
            );
        }
    }
}

fn paint_speaker_icon(
    painter: &egui::Painter,
    center: egui::Pos2,
    volume: f32,
    color: egui::Color32,
) {
    let c = snap_pos(center);
    painter.rect_filled(
        egui::Rect::from_min_max(c + egui::vec2(-6.5, -2.5), c + egui::vec2(-3.2, 2.5)),
        egui::Rounding::same(0.8),
        color,
    );
    let cone = vec![
        c + egui::vec2(-3.5, -2.5),
        c + egui::vec2(0.4, -5.5),
        c + egui::vec2(0.4, 5.5),
        c + egui::vec2(-3.5, 2.5),
    ];
    painter.add(egui::Shape::convex_polygon(cone, color, egui::Stroke::NONE));
    let stroke = egui::Stroke::new(1.4_f32, color);
    if volume <= 0.001 {
        painter.line_segment(
            [c + egui::vec2(2.6, -2.3), c + egui::vec2(6.8, 2.3)],
            stroke,
        );
        painter.line_segment(
            [c + egui::vec2(2.6, 2.3), c + egui::vec2(6.8, -2.3)],
            stroke,
        );
    } else {
        let draw_arc = |radius: f32| {
            let steps = 7;
            let pts: Vec<egui::Pos2> = (0..=steps)
                .map(|i| {
                    let t = i as f32 / steps as f32;
                    let angle = egui::lerp(-0.82_f32..=0.82_f32, t);
                    c + egui::vec2(0.6 + angle.cos() * radius, angle.sin() * radius)
                })
                .collect();
            painter.add(egui::Shape::line(pts, stroke));
        };
        draw_arc(3.0);
        if volume >= 0.65 {
            draw_arc(5.5);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_eq_bars(
    painter: &egui::Painter,
    center: egui::Pos2,
    count: usize,
    bar_w: f32,
    gap: f32,
    max_h: f32,
    animated: bool,
    time_sec: f64,
    color: egui::Color32,
) {
    let total_w = count as f32 * bar_w + (count.saturating_sub(1)) as f32 * gap;
    let start_x = center.x - total_w * 0.5;
    let base_ratios = [0.42_f32, 0.88, 0.56, 0.74];
    let speeds = [5.2_f64, 7.1, 4.6, 6.3];
    let phases = [0.0_f64, 1.4, 2.7, 4.1];
    for i in 0..count {
        let ratio = if animated {
            let s = ((time_sec * speeds[i % speeds.len()] + phases[i % phases.len()]).sin() * 0.5
                + 0.5) as f32;
            0.26 + s * 0.74
        } else {
            base_ratios[i % base_ratios.len()]
        };
        let h = (max_h * ratio).max(bar_w);
        let x = start_x + i as f32 * (bar_w + gap);
        let rect = egui::Rect::from_center_size(
            egui::pos2(x + bar_w * 0.5, center.y),
            egui::vec2(bar_w, h),
        );
        painter.rect_filled(rect, egui::Rounding::same(bar_w * 0.5), color);
    }
}

fn default_output_dir() -> String {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join("Documents")
        .join("hakuen-studio")
        .to_string_lossy()
        .into_owned()
}

fn open_in_file_manager(path: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("explorer")
            .arg(path)
            .creation_flags(0x08000000)
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
}

fn section_title(ui: &mut egui::Ui, title: &str, p: Palette) {
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.add_space(2.0);
        ui.label(
            egui::RichText::new(title)
                .size(12.5)
                .strong()
                .color(p.text_primary),
        );
    });
    ui.add_space(4.0);
}

fn card_frame(ui: &mut egui::Ui, p: Palette, add_contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::none()
        .fill(p.bg_card)
        .rounding(egui::Rounding::same(8.0))
        .stroke(egui::Stroke::new(1.0_f32, p.divider))
        .inner_margin(egui::Margin::symmetric(14.0, 10.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            add_contents(ui);
        });
}

fn card_divider(ui: &mut egui::Ui, p: Palette) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    let y = rect.center().y.floor() + 0.5;
    ui.painter().line_segment(
        [
            egui::pos2(rect.min.x.floor(), y),
            egui::pos2(rect.max.x.ceil(), y),
        ],
        egui::Stroke::new(1.0_f32, p.divider),
    );
}

fn card_row(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: Option<&str>,
    p: Palette,
    add_right: impl FnOnce(&mut egui::Ui),
) {
    let row_h = if subtitle.is_some() { 36.0 } else { 28.0 };
    card_row_sized(ui, title, subtitle, row_h, p, add_right);
}

fn card_row_sized(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: Option<&str>,
    row_h: f32,
    p: Palette,
    add_right: impl FnOnce(&mut egui::Ui),
) {
    let full_w = ui.available_width();
    let (_, row_rect) = ui.allocate_space(egui::vec2(full_w, row_h));

    let mut right_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(row_rect)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    right_ui.spacing_mut().item_spacing.x = 8.0;
    add_right(&mut right_ui);

    let right_left_x = if right_ui.min_rect().is_positive() {
        right_ui.min_rect().min.x
    } else {
        row_rect.max.x
    };
    let left_w = (right_left_x - 12.0 - row_rect.min.x).max(60.0);
    let left_rect = egui::Rect::from_min_max(
        row_rect.min,
        egui::pos2(row_rect.min.x + left_w, row_rect.max.y),
    );

    let mut left_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(left_rect)
            .layout(egui::Layout::top_down(egui::Align::LEFT)),
    );
    left_ui.spacing_mut().item_spacing.y = 1.0;
    let total_text_h = if subtitle.is_some() { 31.0 } else { 16.0 };
    let pad_top = ((left_rect.height() - total_text_h) * 0.5).max(0.0);
    left_ui.add_space(pad_top);
    left_ui.add(
        egui::Label::new(egui::RichText::new(title).size(13.0).color(p.text_primary)).truncate(),
    );
    if let Some(sub) = subtitle {
        let resp = left_ui.add(
            egui::Label::new(egui::RichText::new(sub).size(11.0).color(p.text_muted)).truncate(),
        );
        if sub.len() > 24 {
            resp.on_hover_text(sub);
        }
    }
}

fn slider_value_label(ui: &mut egui::Ui, text: &str, p: Palette) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(52.0, 20.0), egui::Sense::hover());
    ui.painter().text(
        egui::pos2(rect.max.x.round(), rect.center().y.round()),
        egui::Align2::RIGHT_CENTER,
        text,
        egui::FontId::monospace(12.0),
        p.text_muted,
    );
}

fn paint_slider_thumb(ui: &egui::Ui, response: &egui::Response, normalized: f32, p: Palette) {
    let height = response.rect.height();
    let radius = height / 2.5;
    let half_width = radius * 1.5;
    let x = egui::lerp(
        (response.rect.left() + half_width)..=(response.rect.right() - half_width),
        normalized.clamp(0.0, 1.0),
    );
    let rail_height = 2.0;
    let rail = egui::Rect::from_center_size(
        egui::pos2(response.rect.center().x, response.rect.center().y),
        egui::vec2(response.rect.width(), rail_height),
    );
    ui.painter()
        .rect_filled(rail, egui::Rounding::same(rail_height / 2.0), p.divider);
    if x > rail.left() {
        let fill = egui::Rect::from_min_max(rail.min, egui::pos2(x, rail.max.y));
        ui.painter()
            .rect_filled(fill, egui::Rounding::same(rail_height / 2.0), p.accent);
    }
    let thumb = egui::Rect::from_center_size(
        egui::pos2(x, response.rect.center().y),
        egui::vec2(half_width * 2.0, radius * 2.0),
    );
    ui.painter().rect(
        thumb,
        egui::Rounding::same(radius),
        p.text_primary,
        egui::Stroke::new(1.0_f32, p.bg_window),
    );
}

fn add_stable_slider(ui: &mut egui::Ui, slider: impl egui::Widget) -> egui::Response {
    ui.scope(|ui| {
        let visuals = &mut ui.style_mut().visuals.widgets;
        visuals.hovered.expansion = 0.0;
        visuals.active.expansion = 0.0;
        ui.add_sized(egui::vec2(160.0, 20.0), slider)
    })
    .inner
}

fn status_dot(ui: &mut egui::Ui, ok: bool) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
    let color = if ok {
        egui::Color32::from_rgb(48, 209, 88)
    } else {
        egui::Color32::from_rgb(255, 69, 58)
    };
    ui.painter()
        .circle_filled(snap_pos(rect.center()), 4.5, color);
}

fn draw_slim_progress_bar(ui: &mut egui::Ui, clamped: f32, p: Palette) {
    let bar_height = 6.0;
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), bar_height),
        egui::Sense::hover(),
    );
    let snapped = snap_rect(rect);
    let rounding = egui::Rounding::same(bar_height / 2.0);
    ui.painter().rect_filled(snapped, rounding, p.bg_control);
    if clamped > 0.0 {
        let fill_width = (snapped.width() * clamped).round().max(bar_height);
        let fill_rect =
            egui::Rect::from_min_size(snapped.min, egui::vec2(fill_width, snapped.height()));
        ui.painter().rect_filled(fill_rect, rounding, p.accent);
    }
}

fn draw_radio_dot(painter: &egui::Painter, center: egui::Pos2, selected: bool, p: Palette) {
    let c = snap_pos(center);
    if selected {
        painter.circle_filled(c, 7.0, p.accent);
        painter.circle_filled(c, 2.8, egui::Color32::WHITE);
    } else {
        painter.circle_stroke(c, 6.5, egui::Stroke::new(1.2_f32, p.text_muted));
    }
}

fn radio_option(ui: &mut egui::Ui, label: &str, selected: bool, p: Palette) -> bool {
    let font = egui::FontId::proportional(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), p.text_primary);
    let total_w = 22.0 + galley.size().x.ceil();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(total_w, 20.0), egui::Sense::click());
    let dot_c = snap_pos(egui::pos2(rect.min.x + 8.0, rect.center().y));
    draw_radio_dot(ui.painter(), dot_c, selected, p);
    ui.painter().text(
        egui::pos2((rect.min.x + 20.0).round(), rect.center().y.round()),
        egui::Align2::LEFT_CENTER,
        label,
        font,
        if selected {
            p.text_primary
        } else {
            p.text_muted
        },
    );
    resp.clicked()
}

fn draw_nav_chevron_btn(
    ui: &mut egui::Ui,
    left: bool,
    enabled: bool,
    p: Palette,
) -> egui::Response {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), sense);
    let snapped = snap_rect(rect);
    let bg = if enabled && resp.hovered() {
        p.bg_control_hover
    } else {
        p.bg_control
    };
    ui.painter()
        .rect_filled(snapped, egui::Rounding::same(6.0), bg);
    ui.painter().rect_stroke(
        snapped.shrink(0.5),
        egui::Rounding::same(6.0),
        egui::Stroke::new(1.0_f32, p.divider),
    );
    let col = if enabled {
        p.text_primary
    } else {
        p.text_muted
    };
    draw_chevron(ui.painter(), snapped.center(), left, col);
    resp
}

fn draw_nav_row(
    ui: &mut egui::Ui,
    tab: Tab,
    active: bool,
    badge: Option<usize>,
    icon_style: IconStyle,
    p: Palette,
) -> bool {
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), egui::Sense::click());
    let snapped = snap_rect(rect);
    if active {
        ui.painter()
            .rect_filled(snapped, egui::Rounding::same(6.0), p.accent);
    } else if resp.hovered() {
        ui.painter()
            .rect_filled(snapped, egui::Rounding::same(6.0), p.bg_hover);
    }

    let icon_rect = snap_rect(egui::Rect::from_center_size(
        egui::pos2(snapped.min.x + 15.0, snapped.center().y),
        egui::vec2(18.0, 18.0),
    ));
    let (icon_bg, glyph_col) = if active {
        (
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 58),
            egui::Color32::WHITE,
        )
    } else {
        match icon_style {
            IconStyle::Colorful => (tab.icon_bg(), egui::Color32::WHITE),
            IconStyle::Accent => (p.accent, egui::Color32::WHITE),
            IconStyle::Mono => (p.bg_control, p.text_muted),
        }
    };
    ui.painter()
        .rect_filled(icon_rect, egui::Rounding::same(4.5), icon_bg);
    draw_sidebar_icon(ui.painter(), icon_rect, tab, glyph_col);

    let text_col = if active {
        egui::Color32::WHITE
    } else {
        p.text_primary
    };
    ui.painter().text(
        egui::pos2(icon_rect.max.x + 9.0, snapped.center().y.round()),
        egui::Align2::LEFT_CENTER,
        tab.title(),
        egui::FontId::proportional(13.0),
        text_col,
    );

    if let Some(count) = badge {
        let bc = snap_pos(egui::pos2(snapped.max.x - 12.0, snapped.center().y));
        ui.painter().circle_filled(
            bc,
            8.0,
            if active {
                egui::Color32::from_rgba_unmultiplied(255, 255, 255, 72)
            } else {
                p.bg_control
            },
        );
        ui.painter().text(
            bc,
            egui::Align2::CENTER_CENTER,
            count.to_string(),
            egui::FontId::proportional(10.0),
            text_col,
        );
    }

    resp.clicked()
}

fn draw_sidebar_icon(painter: &egui::Painter, rect: egui::Rect, tab: Tab, color: egui::Color32) {
    let c = snap_pos(rect.center());
    let stroke = egui::Stroke::new(1.4_f32, color);
    match tab {
        Tab::Studio => {
            painter.line_segment(
                [c + egui::vec2(-4.0, -3.5), c + egui::vec2(4.0, -3.5)],
                stroke,
            );
            painter.line_segment(
                [c + egui::vec2(-4.0, 0.0), c + egui::vec2(4.0, 0.0)],
                stroke,
            );
            painter.line_segment(
                [c + egui::vec2(-4.0, 3.5), c + egui::vec2(1.5, 3.5)],
                stroke,
            );
        }
        Tab::Voices => {
            painter.line_segment(
                [c + egui::vec2(-4.0, -2.0), c + egui::vec2(-4.0, 2.0)],
                stroke,
            );
            painter.line_segment(
                [c + egui::vec2(0.0, -4.5), c + egui::vec2(0.0, 4.5)],
                stroke,
            );
            painter.line_segment(
                [c + egui::vec2(4.0, -2.5), c + egui::vec2(4.0, 2.5)],
                stroke,
            );
        }
        Tab::Prosody => {
            painter.line_segment(
                [c + egui::vec2(-4.5, -2.5), c + egui::vec2(4.5, -2.5)],
                stroke,
            );
            painter.circle_filled(c + egui::vec2(-1.5, -2.5), 1.8, color);
            painter.line_segment(
                [c + egui::vec2(-4.5, 2.5), c + egui::vec2(4.5, 2.5)],
                stroke,
            );
            painter.circle_filled(c + egui::vec2(2.0, 2.5), 1.8, color);
        }
        Tab::Output => {
            let folder =
                egui::Rect::from_center_size(c + egui::vec2(0.0, 1.0), egui::vec2(9.0, 6.0));
            painter.rect_filled(folder, egui::Rounding::same(1.5), color);
            let tab_rect =
                egui::Rect::from_min_size(folder.min + egui::vec2(0.0, -2.0), egui::vec2(4.0, 2.0));
            painter.rect_filled(tab_rect, egui::Rounding::same(0.8), color);
        }
        Tab::Player => {
            let pts = vec![
                c + egui::vec2(-2.5, -4.0),
                c + egui::vec2(4.0, 0.0),
                c + egui::vec2(-2.5, 4.0),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, egui::Stroke::NONE));
        }
        Tab::Engine => {
            painter.rect_stroke(
                egui::Rect::from_center_size(c, egui::vec2(8.0, 8.0)).shrink(0.5),
                egui::Rounding::same(1.5),
                stroke,
            );
            painter.circle_filled(c, 1.8, color);
        }
        Tab::Appearance => {
            painter.circle_stroke(c, 4.5, stroke);
            painter.rect_filled(
                egui::Rect::from_min_max(c + egui::vec2(0.0, -3.5), c + egui::vec2(3.5, 3.5)),
                egui::Rounding::same(1.0),
                color,
            );
        }
    }
}

fn draw_chevron(painter: &egui::Painter, center: egui::Pos2, left: bool, color: egui::Color32) {
    let c = snap_pos(center);
    let dir = if left { 1.0 } else { -1.0 };
    let stroke = egui::Stroke::new(1.5_f32, color);
    painter.line_segment(
        [
            c + egui::vec2(dir * 2.5, -4.5),
            c + egui::vec2(-dir * 2.5, 0.0),
        ],
        stroke,
    );
    painter.line_segment(
        [
            c + egui::vec2(-dir * 2.5, 0.0),
            c + egui::vec2(dir * 2.5, 4.5),
        ],
        stroke,
    );
}

fn draw_theme_tile(
    ui: &mut egui::Ui,
    mode: ThemeMode,
    selected: bool,
    p: Palette,
) -> egui::Response {
    let (slot, resp) = ui.allocate_exact_size(egui::vec2(56.0, 56.0), egui::Sense::click());
    let thumb = snap_rect(egui::Rect::from_min_size(
        slot.min + egui::vec2(0.0, 2.0),
        egui::vec2(56.0, 36.0),
    ));
    let border_stroke = if selected {
        egui::Stroke::new(2.0_f32, p.accent)
    } else {
        egui::Stroke::new(1.0_f32, p.divider)
    };
    let inset = if selected { 1.0 } else { 0.5 };

    match mode {
        ThemeMode::Auto => {
            let half_w = (thumb.width() * 0.5).round();
            let left_r = egui::Rect::from_min_size(thumb.min, egui::vec2(half_w, thumb.height()));
            let right_r = egui::Rect::from_min_size(
                egui::pos2(thumb.min.x + half_w, thumb.min.y),
                egui::vec2(thumb.width() - half_w, thumb.height()),
            );
            ui.painter().rect_filled(
                left_r,
                egui::Rounding {
                    nw: 6.0,
                    sw: 6.0,
                    ne: 0.0,
                    se: 0.0,
                },
                egui::Color32::from_rgb(138, 184, 240),
            );
            ui.painter().rect_filled(
                right_r,
                egui::Rounding {
                    nw: 0.0,
                    sw: 0.0,
                    ne: 6.0,
                    se: 6.0,
                },
                egui::Color32::from_rgb(76, 56, 130),
            );
            let inner = thumb.shrink(6.0);
            let ih = (inner.width() * 0.5).round();
            ui.painter().rect_filled(
                egui::Rect::from_min_size(inner.min, egui::vec2(ih, inner.height())),
                egui::Rounding {
                    nw: 3.0,
                    sw: 3.0,
                    ne: 0.0,
                    se: 0.0,
                },
                egui::Color32::from_rgb(245, 245, 250),
            );
            ui.painter().rect_filled(
                egui::Rect::from_min_size(
                    egui::pos2(inner.min.x + ih, inner.min.y),
                    egui::vec2(inner.width() - ih, inner.height()),
                ),
                egui::Rounding {
                    nw: 0.0,
                    sw: 0.0,
                    ne: 3.0,
                    se: 3.0,
                },
                egui::Color32::from_rgb(38, 38, 44),
            );
            ui.painter().rect_stroke(
                thumb.shrink(inset),
                egui::Rounding::same(6.0),
                border_stroke,
            );
        }
        _ => {
            let (bg, side, card) = match mode {
                ThemeMode::Light => (
                    egui::Color32::from_rgb(138, 184, 240),
                    egui::Color32::from_rgb(228, 228, 236),
                    egui::Color32::from_rgb(255, 255, 255),
                ),
                ThemeMode::Midnight => (
                    egui::Color32::from_rgb(28, 38, 72),
                    egui::Color32::from_rgb(12, 14, 20),
                    egui::Color32::from_rgb(26, 28, 36),
                ),
                _ => (
                    egui::Color32::from_rgb(76, 56, 130),
                    egui::Color32::from_rgb(22, 22, 26),
                    egui::Color32::from_rgb(42, 42, 48),
                ),
            };
            ui.painter()
                .rect_filled(thumb, egui::Rounding::same(6.0), bg);
            let inner = thumb.shrink(6.0);
            ui.painter()
                .rect_filled(inner, egui::Rounding::same(3.0), card);
            let side_rect =
                egui::Rect::from_min_max(egui::pos2(inner.max.x - 13.0, inner.min.y), inner.max);
            ui.painter().rect_filled(
                side_rect,
                egui::Rounding {
                    nw: 0.0,
                    sw: 0.0,
                    ne: 3.0,
                    se: 3.0,
                },
                side,
            );
            ui.painter().rect_stroke(
                thumb.shrink(inset),
                egui::Rounding::same(6.0),
                border_stroke,
            );
        }
    }

    ui.painter().text(
        egui::pos2(slot.center().x.round(), (slot.max.y - 6.0).round()),
        egui::Align2::CENTER_CENTER,
        mode.label(),
        egui::FontId::proportional(11.0),
        if selected {
            p.text_primary
        } else {
            p.text_muted
        },
    );

    resp
}

fn draw_surface_tile(
    ui: &mut egui::Ui,
    style: SurfaceStyle,
    selected: bool,
    p: Palette,
) -> egui::Response {
    let (slot, resp) = ui.allocate_exact_size(egui::vec2(64.0, 56.0), egui::Sense::click());
    let thumb = snap_rect(egui::Rect::from_min_size(
        slot.min + egui::vec2(0.0, 2.0),
        egui::vec2(64.0, 36.0),
    ));
    let border_stroke = if selected {
        egui::Stroke::new(2.0_f32, p.accent)
    } else {
        egui::Stroke::new(1.0_f32, p.divider)
    };
    let inset = if selected { 1.0 } else { 0.5 };
    let bg = match style {
        SurfaceStyle::Standard => p.bg_control,
        SurfaceStyle::Tinted => blend_color(p.bg_control, p.accent, 0.30),
    };
    ui.painter()
        .rect_filled(thumb, egui::Rounding::same(6.0), bg);
    let bar = snap_rect(egui::Rect::from_center_size(
        thumb.center(),
        egui::vec2(42.0, 12.0),
    ));
    let bar_fill = match style {
        SurfaceStyle::Standard => p.bg_card,
        SurfaceStyle::Tinted => blend_color(p.bg_card, p.accent, 0.42),
    };
    ui.painter()
        .rect_filled(bar, egui::Rounding::same(4.0), bar_fill);
    ui.painter().rect_stroke(
        thumb.shrink(inset),
        egui::Rounding::same(6.0),
        border_stroke,
    );

    ui.painter().text(
        egui::pos2(slot.center().x.round(), (slot.max.y - 6.0).round()),
        egui::Align2::CENTER_CENTER,
        style.label(),
        egui::FontId::proportional(11.0),
        if selected {
            p.text_primary
        } else {
            p.text_muted
        },
    );

    resp
}

fn blend_color(base: egui::Color32, tint: egui::Color32, t: f32) -> egui::Color32 {
    let inv = 1.0 - t;
    egui::Color32::from_rgb(
        (base.r() as f32 * inv + tint.r() as f32 * t)
            .round()
            .clamp(0.0, 255.0) as u8,
        (base.g() as f32 * inv + tint.g() as f32 * t)
            .round()
            .clamp(0.0, 255.0) as u8,
        (base.b() as f32 * inv + tint.b() as f32 * t)
            .round()
            .clamp(0.0, 255.0) as u8,
    )
}

fn lighten_color(c: egui::Color32, add: u8) -> egui::Color32 {
    egui::Color32::from_rgb(
        c.r().saturating_add(add),
        c.g().saturating_add(add),
        c.b().saturating_add(add),
    )
}

fn main() -> eframe::Result<()> {
    set_windows_app_user_model_id();
    let icon = load_app_icon();
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1040.0, 640.0])
        .with_min_inner_size([860.0, 540.0])
        .with_decorations(true)
        .with_transparent(false)
        .with_resizable(true);
    if let Some(ref icon_data) = icon {
        viewport = viewport.with_icon(icon_data.clone());
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        WINDOW_TITLE,
        options,
        Box::new(move |cc| Ok(Box::new(KokoroApp::new(cc, icon.as_ref())))),
    )
}

#[cfg(windows)]
fn set_windows_app_user_model_id() {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "shell32")]
    extern "system" {
        fn SetCurrentProcessExplicitAppUserModelID(app_id: *const u16) -> i32;
    }

    let app_id: Vec<u16> = OsStr::new("HakuenStudio.Desktop")
        .encode_wide()
        .chain(Some(0))
        .collect();
    // The window still works if Windows cannot register the optional taskbar identity.
    let _ = unsafe { SetCurrentProcessExplicitAppUserModelID(app_id.as_ptr()) };
}

#[cfg(windows)]
fn set_windows_taskbar_icon(frame: &eframe::Frame) -> bool {
    use std::ffi::c_void;

    const IMAGE_ICON: u32 = 1;
    const ICON_BIG: usize = 1;
    const ICON_SMALL: usize = 0;
    const GCLP_HICON: i32 = -14;
    const GCLP_HICONSM: i32 = -34;
    const LR_DEFAULTCOLOR: u32 = 0;
    const SM_CXICON: i32 = 11;
    const SM_CXSMICON: i32 = 49;
    const WM_SETICON: u32 = 0x0080;

    #[link(name = "user32")]
    extern "system" {
        fn GetSystemMetrics(index: i32) -> i32;
        fn LoadImageW(
            instance: *mut c_void,
            name: *const u16,
            image_type: u32,
            width: i32,
            height: i32,
            flags: u32,
        ) -> *mut c_void;
        fn SendMessageW(hwnd: *mut c_void, message: u32, wparam: usize, lparam: isize) -> isize;
        fn SetClassLongPtrW(hwnd: *mut c_void, index: i32, value: isize) -> isize;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(module_name: *const u16) -> *mut c_void;
    }

    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(window_handle) = frame.window_handle() else {
        return false;
    };
    let RawWindowHandle::Win32(handle) = window_handle.as_raw() else {
        return false;
    };
    let hwnd = handle.hwnd.get() as *mut c_void;

    let icon_size = unsafe { GetSystemMetrics(SM_CXICON) };
    let module = unsafe { GetModuleHandleW(std::ptr::null()) };
    let big_icon = unsafe {
        LoadImageW(
            module,
            1usize as *const u16,
            IMAGE_ICON,
            icon_size,
            icon_size,
            LR_DEFAULTCOLOR,
        )
    };
    let small_icon = unsafe {
        LoadImageW(
            module,
            1usize as *const u16,
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CXSMICON),
            LR_DEFAULTCOLOR,
        )
    };
    if big_icon.is_null() || small_icon.is_null() {
        return false;
    }

    unsafe {
        SendMessageW(hwnd, WM_SETICON, ICON_BIG, big_icon as isize);
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL, small_icon as isize);
        SetClassLongPtrW(hwnd, GCLP_HICON, big_icon as isize);
        SetClassLongPtrW(hwnd, GCLP_HICONSM, small_icon as isize);
    }
    true
}

#[cfg(not(windows))]
fn set_windows_app_user_model_id() {}