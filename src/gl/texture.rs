use ogl33::*;

//from EXT_texture_filter_anisotropic (ogl33 only has GL 3.3's names)
const GL_TEXTURE_MAX_ANISOTROPY: GLenum = 0x84FE;
const GL_MAX_TEXTURE_MAX_ANISOTROPY: GLenum = 0x84FF;

/// WebGL2 (OpenGL ES 3.0) is stricter than desktop GL 3.3 about texture formats; this swaps in
/// ones it accepts. On the desktop it changes nothing.
#[cfg(target_os = "emscripten")]
fn web_format(internal: GLenum, format: GLenum, kind: GLenum, uploading: bool) -> (GLenum, GLenum, GLenum) {
    match internal {
        //24-bit depth must be uploaded as integers; 32-bit float depth takes GL_FLOAT
        GL_DEPTH_COMPONENT24 if kind == GL_FLOAT => (GL_DEPTH_COMPONENT32F, format, kind),
        //32-bit float textures can't be filtered without an extension
        GL_RGB32F => (GL_RGB16F, format, kind),
        //RGB float textures can't be drawn into, RGBA ones can (with EXT_color_buffer_float)
        GL_RGB16F if !uploading => (GL_RGBA16F, GL_RGBA, kind),
        _ => (internal, format, kind),
    }
}

#[cfg(not(target_os = "emscripten"))]
fn web_format(internal: GLenum, format: GLenum, kind: GLenum, _uploading: bool) -> (GLenum, GLenum, GLenum) {
    (internal, format, kind)
}

/// Any kind of OpenGL texture: a 2D image, a cubemap, a stack of layers...
/// `target` says which (GL_TEXTURE_2D, GL_TEXTURE_CUBE_MAP, GL_TEXTURE_2D_ARRAY).
pub struct Texture {
    pub id: GLuint,
    pub target: GLenum,
}

impl Texture {
    /// A new texture with no image yet. Leaves it bound.
    pub fn new(target: GLenum) -> Self {
        let mut id = 0;
        unsafe {
            glGenTextures(1, &mut id);
            glBindTexture(target, id);
        }
        Self { id, target }
    }

    // ---------- images from files and pixels ----------

    pub fn from_png(path: &str) -> Result<Self, String> {
        let file = std::fs::File::open(crate::find_asset(path))
            .map_err(|e| format!("Couldn't open path {path}: {e}"))?;
        Self::from_png_reader(std::io::BufReader::new(file), path, false)
    }

    pub fn from_png_bytes(bytes: &[u8], name: &str, pixel_art: bool) -> Result<Self, String> {
        Self::from_png_reader(std::io::Cursor::new(bytes), name, pixel_art)
    }

    fn from_png_reader<R: std::io::BufRead + std::io::Seek>(source: R, path: &str, pixel_art: bool) -> Result<Self, String> {
        let mut decoder = png::Decoder::new(source);
        decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
        let mut reader = decoder.read_info().map_err(|e| format!("Couldn't decode path {path}: {e}"))?;
        let size = reader.output_buffer_size().ok_or_else(|| format!("{path} is too large"))?;
        let mut pixels = vec![0; size];
        let info = reader.next_frame(&mut pixels).map_err(|e| format!("Couldn't decode {path}: {e}"))?;
        let pixels = &pixels[..info.buffer_size()];
        let rgba: Vec<u8> = match info.color_type {
            png::ColorType::Rgba => pixels.to_vec(),
            //grey images: spread the grey over red, green and blue
            png::ColorType::GrayscaleAlpha => pixels.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
            png::ColorType::Grayscale => pixels.iter().flat_map(|&g| [g, g, g, 255]).collect(),
            png::ColorType::Rgb => pixels.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
            other => return Err(format!("{path}: can't read {other:?} PNGs")),
        };
        Self::from_rgba(info.width, info.height, &rgba, pixel_art)
    }

    /// An image from 8-bit RGBA pixels, top row first. Repeats when the UVs go past 0..1.
    /// `pixel_art` keeps it blocky instead of smoothing it.
    pub fn from_rgba(width: u32, height: u32, pixels: &[u8], pixel_art: bool) -> Result<Self, String> {
        if pixels.len() < width as usize * height as usize * 4 {
            return Err(format!("{width}x{height} image needs more pixels than the {} bytes given", pixels.len()));
        }
        //OpenGL's rows start at the bottom
        let flipped = flip_rows(pixels, width as usize * 4);
        let (min, mag) = if pixel_art { (GL_NEAREST, GL_NEAREST) } else { (GL_LINEAR_MIPMAP_LINEAR, GL_LINEAR) };
        let texture = Self::new_2d(GL_RGBA8, width as i32, height as i32, GL_RGBA, GL_UNSIGNED_BYTE, Some(&flipped));
        texture.set_filter(min, mag);
        texture.set_wrap(GL_REPEAT);
        texture.generate_mipmaps();
        if !pixel_art {
            texture.set_anisotropy(8.0);
        }
        Ok(texture)
    }

    /// A 1x1 texture (each face/layer too) holding `pixel`, e.g. white to stand in for a missing map.
    pub fn single_pixel(target: GLenum, internal: GLenum, format: GLenum, kind: GLenum, pixel: &[u8]) -> Self {
        let texture = Self::new(target);
        let (internal, format, kind) = web_format(internal, format, kind, true);
        let data = pixel.as_ptr().cast();
        unsafe {
            match target {
                GL_TEXTURE_CUBE_MAP => {
                    for face in 0..6 {
                        glTexImage2D(GL_TEXTURE_CUBE_MAP_POSITIVE_X + face, 0, internal as GLint, 1, 1, 0, format, kind, data);
                    }
                }
                GL_TEXTURE_2D_ARRAY => glTexImage3D(target, 0, internal as GLint, 1, 1, 1, 0, format, kind, data),
                _ => glTexImage2D(target, 0, internal as GLint, 1, 1, 0, format, kind, data),
            }
        }
        texture.set_filter(GL_NEAREST, GL_NEAREST);
        texture
    }

    /// A plain white 1x1 image.
    pub fn white() -> Self {
        Self::single_pixel(GL_TEXTURE_2D, GL_RGBA8, GL_RGBA, GL_UNSIGNED_BYTE, &[255; 4])
    }

    // ---------- textures the renderer draws into ----------

    /// A 2D texture, empty or filled with `pixels` (tightly packed, bottom row first).
    /// `internal` is how the GPU stores it (e.g. GL_RGBA16F, GL_DEPTH_COMPONENT24);
    /// `format` and `kind` describe `pixels` (e.g. GL_RGBA + GL_FLOAT).
    pub fn new_2d(internal: GLenum, width: i32, height: i32, format: GLenum, kind: GLenum, pixels: Option<&[u8]>) -> Self {
        let texture = Self::new(GL_TEXTURE_2D);
        let data = pixels.map_or(std::ptr::null(), |pixels| pixels.as_ptr().cast());
        let (internal, format, kind) = web_format(internal, format, kind, pixels.is_some());
        unsafe {
            glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
            glTexImage2D(GL_TEXTURE_2D, 0, internal as GLint, width, height, 0, format, kind, data);
            glPixelStorei(GL_UNPACK_ALIGNMENT, 4);
        }
        texture.set_wrap(GL_CLAMP_TO_EDGE);
        texture
    }

    /// An empty 2D texture to render into, with one filter for both directions.
    pub fn render_target(internal: GLenum, width: i32, height: i32, format: GLenum, kind: GLenum, filter: GLenum) -> Self {
        let texture = Self::new_2d(internal, width, height, format, kind, None);
        texture.set_filter(filter, filter);
        texture
    }

    /// An empty depth texture.
    pub fn depth(width: i32, height: i32) -> Self {
        Self::render_target(GL_DEPTH_COMPONENT24, width, height, GL_DEPTH_COMPONENT, GL_FLOAT, GL_NEAREST)
    }

    /// An empty cubemap with six square faces.
    pub fn new_cube(internal: GLenum, size: i32, format: GLenum, kind: GLenum) -> Self {
        let texture = Self::new(GL_TEXTURE_CUBE_MAP);
        let (internal, format, kind) = web_format(internal, format, kind, false);
        unsafe {
            for face in 0..6 {
                glTexImage2D(GL_TEXTURE_CUBE_MAP_POSITIVE_X + face, 0, internal as GLint, size, size, 0, format, kind, std::ptr::null());
            }
            glTexParameteri(GL_TEXTURE_CUBE_MAP, GL_TEXTURE_WRAP_R, GL_CLAMP_TO_EDGE as GLint);
        }
        texture.set_filter(GL_LINEAR, GL_LINEAR);
        texture.set_wrap(GL_CLAMP_TO_EDGE);
        texture
    }

    /// An empty stack of 2D layers (used for all the directional/spot shadow maps at once).
    pub fn new_2d_array(internal: GLenum, size: i32, layers: i32, format: GLenum, kind: GLenum) -> Self {
        let texture = Self::new(GL_TEXTURE_2D_ARRAY);
        let (internal, format, kind) = web_format(internal, format, kind, false);
        unsafe {
            glTexImage3D(GL_TEXTURE_2D_ARRAY, 0, internal as GLint, size, size, layers, 0, format, kind, std::ptr::null());
        }
        texture.set_filter(GL_NEAREST, GL_NEAREST);
        texture.set_wrap(GL_CLAMP_TO_EDGE);
        texture
    }

    // ---------- settings ----------

    pub fn bind(&self) {
        unsafe { glBindTexture(self.target, self.id) };
    }

    /// Binds to texture unit `unit` (what a sampler set to that unit reads).
    pub fn bind_to(&self, unit: u32) {
        unsafe {
            glActiveTexture(GL_TEXTURE0 + unit);
            glBindTexture(self.target, self.id);
        }
    }

    pub fn set_filter(&self, min: GLenum, mag: GLenum) {
        self.set_parameter(GL_TEXTURE_MIN_FILTER, min);
        self.set_parameter(GL_TEXTURE_MAG_FILTER, mag);
    }

    pub fn set_wrap(&self, wrap: GLenum) {
        self.set_parameter(GL_TEXTURE_WRAP_S, wrap);
        self.set_parameter(GL_TEXTURE_WRAP_T, wrap);
    }

    /// Makes a depth texture work with shadow samplers: sampling compares against a reference depth
    /// and returns how much passed, blended across neighbouring texels with linear filtering.
    pub fn set_shadow_compare(&self) {
        self.set_parameter(GL_TEXTURE_COMPARE_MODE, GL_COMPARE_REF_TO_TEXTURE);
        self.set_parameter(GL_TEXTURE_COMPARE_FUNC, GL_LEQUAL);
    }

    /// Anisotropic filtering: keeps textures sharp on surfaces seen at a shallow angle (like a
    /// floor), where plain mipmapping blurs them. Core in GL 4.6, an extension before.
    pub fn set_anisotropy(&self, amount: f32) {
        let mut max = 0.0f32;
        unsafe { glGetFloatv(GL_MAX_TEXTURE_MAX_ANISOTROPY, &mut max) };
        if max > 1.0 {
            self.bind();
            unsafe { glTexParameterf(self.target, GL_TEXTURE_MAX_ANISOTROPY, amount.min(max)) };
        }
    }

    pub fn generate_mipmaps(&self) {
        self.bind();
        unsafe { glGenerateMipmap(self.target) };
    }

    fn set_parameter(&self, name: GLenum, value: GLenum) {
        self.bind();
        unsafe { glTexParameteri(self.target, name, value as GLint) };
    }
}

impl Drop for Texture {
    fn drop(&mut self) {
        unsafe { glDeleteTextures(1, &self.id) };
    }
}

/// Reverses the order of the rows of an image (`row` bytes each): OpenGL and image files disagree on which comes first.
pub(crate) fn flip_rows(pixels: &[u8], row: usize) -> Vec<u8> {
    pixels.chunks_exact(row).rev().flatten().copied().collect()
}
