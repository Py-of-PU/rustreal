mod app;
mod appicon;
mod assets;
mod cpp;
mod dock;
mod editor;
mod gvas;
mod icons;
#[cfg(feature = "bevy-runtime")]
mod player;
mod project;
mod rrpf;
mod scene;
mod shader;
mod startup;
mod t3d;
mod theme;
mod viewport;

fn main() -> eframe::Result<()> {
    if let Some(position) = std::env::args().position(|arg| arg == "--play") {
        let Some(path) = std::env::args().nth(position + 1) else {
            eprintln!("usage: rustreal --play <project>");
            return Ok(());
        };
        #[cfg(feature = "bevy-runtime")]
        if let Err(err) = player::run(std::path::Path::new(&path)) {
            eprintln!("player failed: {err}");
        }
        #[cfg(not(feature = "bevy-runtime"))]
        {
            let _ = path;
            eprintln!("This build was compiled without the bevy-runtime feature");
        }
        return Ok(());
    }
    appicon::install_dock_icon();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("rustreal")
        .with_inner_size([1480.0, 940.0])
        .with_min_inner_size([1080.0, 680.0]);
    if let Some(icon) = appicon::window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "rustreal",
        options,
        Box::new(|cc| Ok(Box::new(app::RustrealApp::new(cc)))),
    )
}
