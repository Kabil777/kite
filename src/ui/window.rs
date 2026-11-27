use crate::config::KiteConfig;
use gtk4::{Application, ApplicationWindow};
use gtk4_layer_shell::{KeyboardMode, Layer, LayerShell};

pub fn build_layer_window(app: &Application, cfg: &KiteConfig) -> ApplicationWindow {
    let window = ApplicationWindow::builder()
        .application(app)
        .title("KITE")
        .default_width(cfg.window.width)
        .default_height(cfg.window.height)
        .build();

    window.init_layer_shell();
    window.set_layer(Layer::Overlay);
    window.set_keyboard_mode(KeyboardMode::Exclusive);
    window.set_namespace("kite-shell");

    window.set_anchor(gtk4_layer_shell::Edge::Top, false);
    window.set_anchor(gtk4_layer_shell::Edge::Bottom, false);
    window.set_anchor(gtk4_layer_shell::Edge::Left, false);
    window.set_anchor(gtk4_layer_shell::Edge::Right, false);

    window
}
