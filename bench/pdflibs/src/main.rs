//! One harness for comparing PDF libraries with MuPDF.
//!
//! `pdflibs render ENGINE FILE`  times opening and rendering
//! `pdflibs text ENGINE FILE`    times reading and searching every page
//! `pdflibs diff ENGINE FILE`    compares pictures and characters with MuPDF's
//! `pdflibs png ENGINE FILE PAGE OUT.ppm`
//! `pdflibs parallel FILE N`     searches with zpdf on N threads
//!
//! ENGINE is mupdf, zpdf, hayro, pdf_oxide, pdfium or poppler. PDFium is loaded from
//! `PDFIUM_LIB`, by default the copy LibreOffice installs.

use std::collections::HashMap;
use std::time::Instant;

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use mupdf::{Colorspace, Document, Matrix, TextPageFlags};
use pdf_oxide::rendering::RenderOptions;
use pdf_oxide::search::{SearchOptions, TextSearcher};
use zpdf::{ContentInterpreter, ImageCache, PdfDocument, RenderBackend, TextSpan};

mod pdfium;

const SCALE: f32 = 150.0 / 72.0;
const SAMPLE: usize = 40;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Width, height, RGB.
type Picture = (u32, u32, Vec<u8>);

enum Engine {
    Mupdf(Document),
    Zpdf(PdfDocument),
    Hayro(&'static Pdf, RenderCache<'static>),
    Pdfium(pdfium::Pdfium),
    Oxide(pdf_oxide::PdfDocument),
    Poppler(poppler::Document),
}
impl Engine {
    fn open(name: &str, path: &str) -> Result<Self> {
        Ok(match name {
            "mupdf" => Self::Mupdf(Document::open(path)?),
            "zpdf" => Self::Zpdf(PdfDocument::open(std::fs::read(path)?)?),
            "hayro" => {
                let pdf = Pdf::new(std::fs::read(path)?).map_err(|e| format!("{e:?}"))?;
                Self::Hayro(Box::leak(Box::new(pdf)), RenderCache::new())
            }
            "pdf_oxide" => Self::Oxide(pdf_oxide::PdfDocument::open(path)?),
            "pdfium" => Self::Pdfium(pdfium::Pdfium::open(path)?),
            "poppler" => {
                let full = std::fs::canonicalize(path)?;
                let uri = format!("file://{}", full.display());
                Self::Poppler(poppler::Document::from_file(&uri, None)?)
            }
            _ => return Err("unknown engine".into()),
        })
    }

    fn pages(&self) -> Result<usize> {
        Ok(match self {
            Self::Mupdf(d) => d.page_count()? as usize,
            Self::Zpdf(d) => d.page_count(),
            Self::Hayro(d, _) => d.pages().len(),
            Self::Pdfium(d) => d.pages(),
            Self::Oxide(d) => d.page_count()?,
            Self::Poppler(d) => d.n_pages() as usize,
        })
    }

    fn render(&self, i: usize) -> Result<Picture> {
        Ok(match self {
            Self::Mupdf(d) => {
                let list = d.load_page(i as i32)?.to_display_list(true)?;
                let p = list.to_pixmap(
                    &Matrix::new_scale(SCALE, SCALE),
                    &Colorspace::device_rgb(),
                    false,
                )?;
                let (w, h, n, stride) =
                    (p.width(), p.height(), p.n() as usize, p.stride() as usize);
                let s = p.samples();
                let mut out = Vec::with_capacity((w * h * 3) as usize);
                for y in 0..h as usize {
                    for x in 0..w as usize {
                        out.extend_from_slice(&s[y * stride + x * n..][..3]);
                    }
                }
                (w, h, out)
            }
            Self::Zpdf(d) => {
                let p = zpdf::interpret_page(d, i, Default::default())?;
                let mut r = zpdf::cpu::CpuRenderer::new()
                    .with_fonts(&p.fonts)
                    .with_images(&p.images);
                let img = r.render_display_list(&p.display_list, SCALE)?;
                (img.width, img.height, rgb(&img.data))
            }
            Self::Hayro(d, cache) => {
                let page = d.pages().get(i).ok_or("no page")?;
                let (w, h) = page.render_dimensions();
                if w.max(h) * SCALE > 8000.0 {
                    return Err("page too large".into());
                }
                let p = hayro::render(
                    page,
                    cache,
                    &InterpreterSettings::default(),
                    &RenderSettings::default(),
                    &PixmapSettings { x_scale: SCALE, y_scale: SCALE, bg_color: WHITE },
                );
                (p.width().into(), p.height().into(), rgb(p.data_as_u8_slice()))
            }
            Self::Pdfium(d) => d.render(i, SCALE).ok_or("not rendered")?,
            Self::Oxide(d) => {
                let options = RenderOptions::with_dpi(150).as_raw();
                let img = pdf_oxide::rendering::render_page(d, i, &options)?;
                (img.width, img.height, rgb(&img.data))
            }
            Self::Poppler(d) => {
                let page = d.page(i as i32).ok_or("no page")?;
                let (w, h) = page.size();
                let scale = f64::from(SCALE);
                let (w, h) = ((w * scale).ceil() as i32, (h * scale).ceil() as i32);
                if w.max(h) > 8000 {
                    return Err("page too large".into());
                }
                let mut surface = cairo::ImageSurface::create(cairo::Format::Rgb24, w, h)?;
                {
                    let context = cairo::Context::new(&surface)?;
                    context.set_source_rgb(1.0, 1.0, 1.0);
                    context.paint()?;
                    context.scale(scale, scale);
                    page.render(&context);
                }
                surface.flush();
                let stride = surface.stride() as usize;
                let data = surface.data()?;
                let mut out = Vec::with_capacity((w * h * 3) as usize);
                for y in 0..h as usize {
                    for x in 0..w as usize {
                        let p = &data[y * stride + x * 4..][..4];
                        out.extend_from_slice(&[p[2], p[1], p[0]]);
                    }
                }
                (w as u32, h as u32, out)
            }
        })
    }

    /// The text of a page.
    fn text(&self, i: usize) -> Result<String> {
        Ok(match self {
            Self::Mupdf(d) => {
                let t = d.load_page(i as i32)?.to_text_page(TextPageFlags::empty())?;
                let mut s = String::new();
                for b in t.blocks() {
                    for l in b.lines() {
                        s.extend(l.chars().filter_map(|c| c.char()));
                        s.push('\n');
                    }
                }
                s
            }
            Self::Zpdf(d) => zpdf::spans_to_text(spans(d, i)?, 2.0),
            Self::Hayro(..) => return Err("no text extraction".into()),
            Self::Pdfium(d) => d.text(i).ok_or("no page")?,
            Self::Oxide(d) => d.extract_text(i)?,
            Self::Poppler(d) => d
                .page(i as i32)
                .ok_or("no page")?
                .text()
                .map(String::from)
                .unwrap_or_default(),
        })
    }

    /// Reads a page with the places of its text and counts the matches of
    /// "the", ignoring case: the number of hits and of characters.
    fn search(&self, i: usize) -> Result<(usize, usize)> {
        Ok(match self {
            Self::Mupdf(d) => {
                let t = d.load_page(i as i32)?.to_text_page(TextPageFlags::empty())?;
                let hits = t.search("the")?.len();
                let chars = t
                    .blocks()
                    .flat_map(|b| b.lines().map(|l| l.chars().count()).collect::<Vec<_>>())
                    .sum();
                (hits, chars)
            }
            Self::Zpdf(d) => {
                let s = spans(d, i)?;
                let chars = s.iter().map(|s| s.text.chars().count()).sum();
                (zpdf::search_spans(&s, "the", false).len(), chars)
            }
            Self::Hayro(..) => return Err("no search".into()),
            Self::Pdfium(d) => d.search(i, "the").ok_or("no page")?,
            Self::Oxide(d) => {
                let options = SearchOptions::case_insensitive();
                let regex = regex::Regex::new("(?i)the")?;
                let hits = TextSearcher::search_page(d, i, &regex, &options)?.len();
                (hits, d.extract_chars(i)?.len())
            }
            Self::Poppler(d) => {
                let page = d.page(i as i32).ok_or("no page")?;
                let chars = page.text().map_or(0, |t| t.chars().count());
                (page.find_text("the").len(), chars)
            }
        })
    }
}

fn rgb(rgba: &[u8]) -> Vec<u8> {
    rgba.chunks_exact(4).flat_map(|c| [c[0], c[1], c[2]]).collect()
}

fn spans(d: &PdfDocument, i: usize) -> Result<Vec<TextSpan>> {
    let page = d.page(i)?;
    let mut fonts = d.load_page_fonts(&page);
    let mut images = ImageCache::new();
    let content = d.page_content_bytes(&page)?;
    let mut spans = Vec::new();
    let _ = ContentInterpreter::new(page.effective_box())
        .with_page_rotation(page.rotate)
        .with_fonts(&mut fonts)
        .with_document(d.file(), &page.resources)
        .with_images(&mut images)
        .with_text_sink(&mut spans)
        .with_text_geometry(true)
        .interpret(&content);
    Ok(spans)
}

fn sample(n: usize) -> impl Iterator<Item = usize> {
    let k = n.min(SAMPLE);
    (0..k).map(move |i| i * n / k)
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}

fn peak_kb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .unwrap_or_default()
        .lines()
        .find(|l| l.starts_with("VmHWM"))
        .and_then(|l| l.split_whitespace().nth(1)?.parse().ok())
        .unwrap_or(0)
}

fn counted(s: &str) -> HashMap<char, i64> {
    let mut m = HashMap::new();
    for c in s.chars().filter(|c| !c.is_whitespace()) {
        *m.entry(c).or_insert(0) += 1;
    }
    m
}

/// The share of inked 8 by 8 cells whose mean darkness differs clearly, so
/// that differences of antialiasing do not count.
fn differs(a: &Picture, b: &Picture) -> f64 {
    let (w, h) = (a.0.min(b.0) / 8, a.1.min(b.1) / 8);
    let cell = |img: &Picture, cx: u32, cy: u32| -> i32 {
        let mut sum = 0u32;
        for y in cy * 8..cy * 8 + 8 {
            for x in cx * 8..cx * 8 + 8 {
                let o = ((y * img.0 + x) * 3) as usize;
                sum += img.2[o..o + 3].iter().map(|&v| u32::from(v)).sum::<u32>();
            }
        }
        (sum / 192) as i32
    };
    let (mut bad, mut inked) = (0u32, 0u32);
    for cy in 0..h {
        for cx in 0..w {
            let (p, q) = (cell(a, cx, cy), cell(b, cx, cy));
            if p < 250 || q < 250 {
                inked += 1;
                bad += u32::from((p - q).abs() > 32);
            }
        }
    }
    f64::from(bad) / f64::from(inked.max(1))
}

fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| a.get(i).map(String::as_str).ok_or("missing argument");
    match arg(0)? {
        "render" => {
            let t = Instant::now();
            let engine = Engine::open(arg(1)?, arg(2)?)?;
            let n = engine.pages()?;
            let open = ms(t);
            let mut times = Vec::new();
            let mut failed = 0;
            for i in sample(n) {
                let t = Instant::now();
                failed += u32::from(engine.render(i).is_err());
                times.push(ms(t));
            }
            let total: f64 = times.iter().sum();
            let first = times.first().copied().unwrap_or(0.0);
            times.sort_by(f64::total_cmp);
            let median = times.get(times.len() / 2).copied().unwrap_or(0.0);
            println!(
                "{{\"pages\":{n},\"open\":{open:.3},\"first\":{first:.2},\"median\":{median:.2},\"total\":{total:.1},\"failed\":{failed},\"peak_kb\":{}}}",
                peak_kb()
            );
        }
        "text" => {
            let t = Instant::now();
            let engine = Engine::open(arg(1)?, arg(2)?)?;
            let (mut hits, mut chars) = (0, 0);
            for i in 0..engine.pages()? {
                let (h, c) = engine.search(i)?;
                hits += h;
                chars += c;
            }
            println!("{{\"ms\":{:.2},\"hits\":{hits},\"chars\":{chars}}}", ms(t));
        }
        "diff" => {
            let name = arg(1)?;
            let mupdf = Engine::open("mupdf", arg(2)?)?;
            let other = Engine::open(name, arg(2)?)?;
            let n = mupdf.pages()?.min(other.pages()?);
            let (mut worst, mut sum, mut compared, mut sizes) = (0.0f64, 0.0, 0, 0);
            let (mut common, mut ours, mut theirs) = (0i64, 0i64, 0i64);
            for i in sample(n) {
                if name != "hayro" {
                    let m = counted(&mupdf.text(i)?);
                    let o = counted(&other.text(i).unwrap_or_default());
                    ours += m.values().sum::<i64>();
                    theirs += o.values().sum::<i64>();
                    common += m
                        .iter()
                        .map(|(c, v)| (*v).min(o.get(c).copied().unwrap_or(0)))
                        .sum::<i64>();
                }
                let (Ok(x), Ok(y)) = (mupdf.render(i), other.render(i)) else { continue };
                if x.0.abs_diff(y.0) > 2 || x.1.abs_diff(y.1) > 2 {
                    sizes += 1;
                    continue;
                }
                let d = differs(&x, &y);
                sum += d;
                compared += 1;
                worst = worst.max(d);
            }
            println!(
                "{{\"compared\":{compared},\"mean\":{:.4},\"worst\":{worst:.4},\"sizes\":{sizes},\"mupdf_chars\":{ours},\"chars\":{theirs},\"common\":{common}}}",
                sum / f64::from(compared.max(1))
            );
        }
        "png" => {
            let page: usize = arg(3)?.parse()?;
            let (w, h, data) = Engine::open(arg(1)?, arg(2)?)?.render(page)?;
            let mut out = format!("P6 {w} {h} 255\n").into_bytes();
            out.extend(data);
            std::fs::write(arg(4)?, out)?;
        }
        "parallel" => {
            let threads: usize = arg(2)?.parse()?;
            let data = std::fs::read(arg(1)?)?;
            let t = Instant::now();
            let hits: usize = std::thread::scope(|scope| {
                let running: Vec<_> = (0..threads)
                    .map(|first| {
                        let data = &data;
                        scope.spawn(move || {
                            let d = PdfDocument::open(data.clone()).ok()?;
                            let mut hits = 0;
                            for i in (first..d.page_count()).step_by(threads) {
                                let s = spans(&d, i).ok()?;
                                hits += zpdf::search_spans(&s, "the", false).len();
                            }
                            Some(hits)
                        })
                    })
                    .collect();
                running.into_iter().filter_map(|h| h.join().ok().flatten()).sum()
            });
            println!("{{\"threads\":{threads},\"ms\":{:.0},\"hits\":{hits}}}", ms(t));
        }
        _ => return Err("unknown mode".into()),
    }
    Ok(())
}
