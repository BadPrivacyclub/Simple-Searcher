//! Renders `crates/app/ui/icon.svg` into `crates/app/res/app.ico` with every size the
//! Windows shell asks for. Sizes up to `SMALL` come from `icon-small.svg`, a simpler
//! drawing with thicker lines that stays readable in the tray and the title bar.
//! The installer wizard images come from `installer/wizard.svg` and the icon.
//! With `--preview <file.png>` it also writes a sheet of all sizes on a dark and a
//! light background.

use std::path::{Path, PathBuf};

use resvg::tiny_skia::{Color, Pixmap, PixmapPaint, Transform};
use resvg::usvg::{Options, Resolvers, Tree};

/// Sizes of the taskbar, Explorer views, Alt+Tab and the title bar at 100% to 200% scale.
const SIZES: [u32; 9] = [16, 20, 24, 32, 40, 48, 64, 128, 256];
const SMALL: u32 = 24;

struct Drawings {
    full: Tree,
    small: Tree,
}

impl Drawings {
    fn for_size(&self, size: u32) -> &Tree {
        if size <= SMALL {
            &self.small
        } else {
            &self.full
        }
    }
}

fn render(tree: &Tree, size: u32) -> Pixmap {
    render_width(tree, size)
}

/// Renders the drawing scaled to `width`, keeping its aspect ratio.
fn render_width(tree: &Tree, width: u32) -> Pixmap {
    let scale = width as f32 / tree.size().width();
    let height = (tree.size().height() * scale).round() as u32;
    let mut pixmap = Pixmap::new(width, height).expect("image size is not zero");
    resvg::render(
        tree,
        Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    pixmap
}

/// Display scales the installer wizard images are written for, in percent.
const WIZARD_SCALES: [u32; 4] = [100, 125, 150, 200];

/// Writes `installer/wizard-<scale>.png` for the side panel of the first and last
/// pages and `installer/wizard-small-<scale>.png` for the page headers. Inno Setup
/// picks the file that fits the display scale.
fn write_wizard_images(
    drawings: &Drawings,
    panel: &Tree,
    dir: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    for scale in WIZARD_SCALES {
        let width = 164 * scale / 100;
        render_width(panel, width).save_png(dir.join(format!("wizard-{scale}.png")))?;
        let size = 58 * scale / 100;
        render(drawings.for_size(size), size)
            .save_png(dir.join(format!("wizard-small-{scale}.png")))?;
    }
    Ok(())
}

/// Straight alpha RGBA, the layout ICO entries are stored in.
fn straight_rgba(pixmap: &Pixmap) -> Vec<u8> {
    pixmap
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect()
}

fn write_ico(drawings: &Drawings, path: &Path) -> std::io::Result<()> {
    let mut dir = ico::IconDir::new(ico::ResourceType::Icon);
    for size in SIZES {
        let pixmap = render(drawings.for_size(size), size);
        let image = ico::IconImage::from_rgba_data(size, size, straight_rgba(&pixmap));
        dir.add_entry(ico::IconDirEntry::encode(&image)?);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    dir.write(std::fs::File::create(path)?)
}

fn write_preview(drawings: &Drawings, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    const GAP: u32 = 16;
    let width = SIZES.iter().map(|s| s + GAP).sum::<u32>() + GAP;
    let row = SIZES[SIZES.len() - 1] + 2 * GAP;
    let mut sheet = Pixmap::new(width, 2 * row).ok_or("preview size")?;
    sheet.fill(Color::from_rgba8(0x15, 0x19, 0x24, 0xff));
    let light = resvg::tiny_skia::Rect::from_xywh(0.0, row as f32, width as f32, row as f32)
        .ok_or("preview rect")?;
    let mut paint = resvg::tiny_skia::Paint::default();
    paint.set_color_rgba8(0xf3, 0xf3, 0xf3, 0xff);
    sheet.fill_rect(light, &paint, Transform::identity(), None);
    for top in [GAP, row + GAP] {
        let mut x = GAP;
        for size in SIZES {
            let icon = render(drawings.for_size(size), size);
            let y = top + SIZES[SIZES.len() - 1] - size;
            sheet.draw_pixmap(
                x as i32,
                y as i32,
                icon.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
            x += size + GAP;
        }
    }
    sheet.save_png(path)?;
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let app = root.join("crates/app");
    let installer = root.join("installer");
    // Images inside a drawing, such as the icon in the wizard panel, are resolved
    // relative to the drawing's folder.
    let load = |path: PathBuf| -> Result<Tree, Box<dyn std::error::Error>> {
        let svg = std::fs::read(&path)?;
        let options = Options {
            resources_dir: path.parent().map(Path::to_path_buf),
            ..Options::default()
        };
        Ok(Tree::from_data(&svg, &options, &Resolvers::default())?)
    };
    let drawings = Drawings {
        full: load(app.join("ui/icon.svg"))?,
        small: load(app.join("ui/icon-small.svg"))?,
    };

    let ico = app.join("res/app.ico");
    write_ico(&drawings, &ico)?;
    println!("wrote {}", ico.display());

    write_wizard_images(&drawings, &load(installer.join("wizard.svg"))?, &installer)?;
    println!("wrote the wizard images in {}", installer.display());

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--preview" {
            let path = PathBuf::from(args.next().ok_or("--preview needs a file")?);
            write_preview(&drawings, &path)?;
            println!("wrote {}", path.display());
        }
    }
    Ok(())
}
