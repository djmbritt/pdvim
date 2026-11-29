//! The few PDFium functions the harness needs, loaded from a shared library.
//! LibreOffice's build leaves out functions that the `pdfium-render` crate
//! insists on, so they are declared here.

use std::ffi::{CString, c_char, c_int, c_ulong, c_void};

use libloading::Library;

type Handle = *mut c_void;

macro_rules! functions {
    ($($name:ident: fn($($arg:ty),*) $(-> $out:ty)?;)*) => {
        #[allow(non_snake_case)]
        struct Functions { $($name: unsafe extern "C" fn($($arg),*) $(-> $out)?,)* }
        impl Functions {
            fn load(library: &'static Library) -> Result<Self, libloading::Error> {
                // SAFETY: the signatures are those of PDFium's public headers.
                unsafe { Ok(Self { $($name: *library.get(stringify!($name).as_bytes())?,)* }) }
            }
        }
    };
}

functions! {
    FPDF_InitLibrary: fn();
    FPDF_LoadDocument: fn(*const c_char, *const c_char) -> Handle;
    FPDF_GetPageCount: fn(Handle) -> c_int;
    FPDF_LoadPage: fn(Handle, c_int) -> Handle;
    FPDF_ClosePage: fn(Handle);
    FPDF_GetPageWidthF: fn(Handle) -> f32;
    FPDF_GetPageHeightF: fn(Handle) -> f32;
    FPDFBitmap_Create: fn(c_int, c_int, c_int) -> Handle;
    FPDFBitmap_FillRect: fn(Handle, c_int, c_int, c_int, c_int, c_ulong) -> c_int;
    FPDF_RenderPageBitmap: fn(Handle, Handle, c_int, c_int, c_int, c_int, c_int, c_int);
    FPDFBitmap_GetBuffer: fn(Handle) -> *const u8;
    FPDFBitmap_GetStride: fn(Handle) -> c_int;
    FPDFBitmap_Destroy: fn(Handle);
    FPDFText_LoadPage: fn(Handle) -> Handle;
    FPDFText_ClosePage: fn(Handle);
    FPDFText_CountChars: fn(Handle) -> c_int;
    FPDFText_GetText: fn(Handle, c_int, c_int, *mut u16) -> c_int;
    FPDFText_FindStart: fn(Handle, *const u16, c_ulong, c_int) -> Handle;
    FPDFText_FindNext: fn(Handle) -> c_int;
    FPDFText_FindClose: fn(Handle);
}

/// An open document. It lasts as long as the process.
pub struct Pdfium {
    f: Functions,
    document: Handle,
}

impl Pdfium {
    pub fn open(path: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let at = std::env::var("PDFIUM_LIB")
            .unwrap_or_else(|_| "/usr/lib/libreoffice/program/libpdfiumlo.so".into());
        // SAFETY: loading PDFium runs no code that needs anything of us.
        let library = Box::leak(Box::new(unsafe { Library::new(at)? }));
        let f = Functions::load(library)?;
        let path = CString::new(path)?;
        // SAFETY: the library is initialised once, and the path is a C string.
        let document = unsafe {
            (f.FPDF_InitLibrary)();
            (f.FPDF_LoadDocument)(path.as_ptr(), std::ptr::null())
        };
        if document.is_null() {
            return Err("PDFium could not open the document".into());
        }
        Ok(Self { f, document })
    }

    pub fn pages(&self) -> usize {
        // SAFETY: the document is open.
        usize::try_from(unsafe { (self.f.FPDF_GetPageCount)(self.document) }).unwrap_or(0)
    }

    fn with_page<T>(&self, i: usize, read: impl FnOnce(Handle) -> T) -> Option<T> {
        // SAFETY: the page is closed after its last use.
        unsafe {
            let page = (self.f.FPDF_LoadPage)(self.document, i.try_into().ok()?);
            if page.is_null() {
                return None;
            }
            let out = read(page);
            (self.f.FPDF_ClosePage)(page);
            Some(out)
        }
    }

    /// Width, height and RGB, with annotations.
    pub fn render(&self, i: usize, scale: f32) -> Option<(u32, u32, Vec<u8>)> {
        const ANNOTATIONS: c_int = 1;
        self.with_page(i, |page| {
            // SAFETY: the bitmap is read within its stride and height.
            unsafe {
                let w = ((self.f.FPDF_GetPageWidthF)(page) * scale).ceil() as c_int;
                let h = ((self.f.FPDF_GetPageHeightF)(page) * scale).ceil() as c_int;
                if w <= 0 || h <= 0 || w.max(h) > 8000 {
                    return None;
                }
                let bitmap = (self.f.FPDFBitmap_Create)(w, h, 0);
                if bitmap.is_null() {
                    return None;
                }
                (self.f.FPDFBitmap_FillRect)(bitmap, 0, 0, w, h, 0xFFFF_FFFF);
                (self.f.FPDF_RenderPageBitmap)(bitmap, page, 0, 0, w, h, 0, ANNOTATIONS);
                let stride = (self.f.FPDFBitmap_GetStride)(bitmap) as usize;
                let data = std::slice::from_raw_parts(
                    (self.f.FPDFBitmap_GetBuffer)(bitmap),
                    stride * h as usize,
                );
                let mut out = Vec::with_capacity((w * h * 3) as usize);
                for row in data.chunks_exact(stride) {
                    for p in row.chunks_exact(4).take(w as usize) {
                        out.extend_from_slice(&[p[2], p[1], p[0]]);
                    }
                }
                (self.f.FPDFBitmap_Destroy)(bitmap);
                Some((w as u32, h as u32, out))
            }
        })
        .flatten()
    }

    pub fn text(&self, i: usize) -> Option<String> {
        self.with_page(i, |page| {
            // SAFETY: the buffer holds the characters asked for and a nul.
            unsafe {
                let text = (self.f.FPDFText_LoadPage)(page);
                let count = (self.f.FPDFText_CountChars)(text).max(0);
                let mut buffer = vec![0u16; count as usize * 2 + 1];
                let wrote = (self.f.FPDFText_GetText)(text, 0, count, buffer.as_mut_ptr());
                (self.f.FPDFText_ClosePage)(text);
                buffer.truncate((wrote.max(1) - 1) as usize);
                String::from_utf16_lossy(&buffer)
            }
        })
    }

    /// The matches of `needle`, ignoring case, and the characters of a page.
    pub fn search(&self, i: usize, needle: &str) -> Option<(usize, usize)> {
        let needle: Vec<u16> = needle.encode_utf16().chain([0]).collect();
        self.with_page(i, |page| {
            // SAFETY: the needle ends in a nul; each handle is closed.
            unsafe {
                let text = (self.f.FPDFText_LoadPage)(page);
                let count = (self.f.FPDFText_CountChars)(text).max(0) as usize;
                let find = (self.f.FPDFText_FindStart)(text, needle.as_ptr(), 0, 0);
                let mut hits = 0;
                while (self.f.FPDFText_FindNext)(find) != 0 {
                    hits += 1;
                }
                (self.f.FPDFText_FindClose)(find);
                (self.f.FPDFText_ClosePage)(text);
                (hits, count)
            }
        })
    }
}
