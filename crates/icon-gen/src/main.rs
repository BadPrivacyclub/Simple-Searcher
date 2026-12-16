//! Renders `crates/app/ui/icon.svg` into `crates/app/res/app.ico` with every size the
//! Windows shell asks for. Sizes up to `SMALL` come from `icon-small.svg`, a simpler
//! drawing with thicker lines that stays readable in the tray and the title bar.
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
    let mut pixmap = Pixmap::new(size, size).expect("icon size is not zero");
    let scale = size as f32 / tree.size().width();
    resvg::render(
        tree,
        Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    pixmap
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
    let app = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../app");
    let load = |name: &str| -> Result<Tree, Box<dyn std::error::Error>> {
        let svg = std::fs::read(app.join("ui").join(name))?;
        Ok(Tree::from_data(
            &svg,
            &Options::default(),
            &Resolvers::default(),
        )?)
    };
    let drawings = Drawings {
        full: load("icon.svg")?,
        small: load("icon-small.svg")?,
    };

    let ico = app.join("res/app.ico");
    write_ico(&drawings, &ico)?;
    println!("wrote {}", ico.display());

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
