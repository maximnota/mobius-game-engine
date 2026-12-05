use ogl33::*;

//from EXT_texture_filter_anisotropic (ogl33 only has GL 3.3's names)
const GL_TEXTURE_MAX_ANISOTROPY: GLenum = 0x84FE;
const GL_MAX_TEXTURE_MAX_ANISOTROPY: GLenum = 0x84FF;

pub struct Texture(pub GLuint);
impl Texture {
    pub fn new() -> Option<Self> {
        let mut texture = 0;
        unsafe { glGenTextures(1, &mut texture); };
        if texture != 0 { Some(Self(texture)) }
        else {None}
    }

    pub fn bind(&self) {
        unsafe { glBindTexture(GL_TEXTURE_2D, self.0); }
    }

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
        decoder.set_transformations(
            png::Transformations::normalize_to_color8()|
            png::Transformations::ALPHA
        );

        let mut reader = decoder.read_info()
            .map_err(|e| format!("Couldn't decode path {path}: {e}"))?;

        let size = reader.output_buffer_size()
            .ok_or_else(|| format!("{path} is too large"))?;

        let mut pixels = vec![0; size];

        let info = reader.next_frame(&mut pixels)
            .map_err(|e| format!("Couldn't decode {path}: {e}"))?;

        if info.color_type != png::ColorType::Rgba {
            return Err(format!("{path} must be a color PNG, not grayscale"))
        }

        Self::from_rgba(info.width, info.height, &pixels[..info.buffer_size()], pixel_art)
    }

    pub fn from_rgba(width: u32, height: u32, pixels: &[u8], pixel_art: bool) -> Result<Self, String> {
        let row = width as usize * 4;
        let flipped: Vec<u8> = pixels
            .chunks_exact(row)
            .rev()
            .flatten()
            .copied()
            .collect();

        let texture = Self::new()
            .ok_or_else(|| "Couldn't make a texture".to_string())?;
        texture.bind();

        unsafe {
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_REPEAT as GLint);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_REPEAT as GLint);

            if pixel_art {
                glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST as GLint);
                glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST as GLint);
            } else {
                glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR_MIPMAP_LINEAR as GLint);
                glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR as GLint);
                //anisotropic filtering: keeps textures sharp on surfaces seen at a shallow angle
                //(like a floor), where plain mipmapping blurs them. Core in GL 4.6, an extension before.
                let mut max_anisotropy = 0.0f32;
                glGetFloatv(GL_MAX_TEXTURE_MAX_ANISOTROPY, &mut max_anisotropy);
                if max_anisotropy > 1.0 {
                    glTexParameterf(GL_TEXTURE_2D, GL_TEXTURE_MAX_ANISOTROPY, max_anisotropy.min(8.0));
                }
            }

            glTexImage2D(
                GL_TEXTURE_2D,
                0,
                GL_RGBA as GLint,
                width.try_into().unwrap(),
                height.try_into().unwrap(),
                0,
                GL_RGBA,
                GL_UNSIGNED_BYTE,
                flipped.as_ptr().cast(),
            );
            glGenerateMipmap(GL_TEXTURE_2D);
        }

        Ok(texture)
    }
}
