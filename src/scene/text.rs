use std::collections::HashMap;

use glam::*;

use crate::geometry::{Mesh, Vertex};
use crate::gl::Texture;
use super::Transform;

const ATLAS_WIDTH: usize = 1024;
const PADDING: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FontId(pub(crate) usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextId(pub(crate) usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

pub(crate) struct Glyph {
    pub(crate) uv_min: Vec2,
    pub(crate) uv_max: Vec2,
    pub(crate) min: Vec2,
    pub(crate) max: Vec2,
    pub(crate) advance: f32,
}

pub struct Font {
    inner: fontdue::Font,
    glyphs: HashMap<char, Glyph>,
    pub(crate) texture: Texture,
    size: f32,
    scale: f32,
    line_height: f32,
    pub(crate) ascent: f32,
    descent: f32,
}

impl Font {
    /// From one line's top to the next's, per point of size.
    pub(crate) fn line_height(&self) -> f32 {
        self.ascent - self.descent
    }

    pub fn from_bytes(bytes: &[u8], size: f32) -> Result<Self, String> {
        let inner = fontdue::Font::from_bytes(bytes, fontdue::FontSettings { scale: size, ..Default::default() })
            .map_err(|e| format!("Couldn't read font: {e}"))?;
        let line = inner.horizontal_line_metrics(size)
            .ok_or_else(|| "Font has no horizontal metrics".to_string())?;

        let bitmaps: Vec<(char, fontdue::Metrics, Vec<u8>)> = (' '..='~')
            .map(|c| {
                let (metrics, bitmap) = inner.rasterize(c, size);
                (c, metrics, bitmap)
            })
            .collect();

        let mut placements = Vec::new();
        let (mut x, mut y, mut row_height) = (PADDING, PADDING, 0);
        for (_, metrics, _) in &bitmaps {
            if x + metrics.width + PADDING > ATLAS_WIDTH {
                x = PADDING;
                y += row_height + PADDING;
                row_height = 0;
            }
            placements.push((x, y));
            x += metrics.width + PADDING;
            row_height = row_height.max(metrics.height);
        }
        let atlas_height = (y + row_height + PADDING).next_power_of_two();

        let mut pixels = vec![255u8; ATLAS_WIDTH * atlas_height * 4];
        for pixel in pixels.chunks_exact_mut(4) {
            pixel[3] = 0;
        }

        let scale = 1.0 / line.new_line_size;
        let mut glyphs = HashMap::new();
        for ((c, metrics, bitmap), (gx, gy)) in bitmaps.iter().zip(placements) {
            for row in 0..metrics.height {
                for col in 0..metrics.width {
                    pixels[((gy + row) * ATLAS_WIDTH + gx + col) * 4 + 3] = bitmap[row * metrics.width + col];
                }
            }
            let width = ATLAS_WIDTH as f32;
            let height = atlas_height as f32;
            glyphs.insert(*c, Glyph {
                uv_min: Vec2::new(gx as f32 / width, 1.0 - (gy + metrics.height) as f32 / height),
                uv_max: Vec2::new((gx + metrics.width) as f32 / width, 1.0 - gy as f32 / height),
                min: Vec2::new(metrics.xmin as f32, metrics.ymin as f32) * scale,
                max: Vec2::new((metrics.xmin + metrics.width as i32) as f32, (metrics.ymin + metrics.height as i32) as f32) * scale,
                advance: metrics.advance_width * scale,
            });
        }

        let texture = Texture::from_rgba(ATLAS_WIDTH as u32, atlas_height as u32, &pixels, false)?;

        Ok(Self {
            inner,
            glyphs,
            texture,
            size,
            scale,
            line_height: 1.0,
            ascent: line.ascent * scale,
            descent: line.descent * scale,
        })
    }

    fn kern(&self, left: char, right: char) -> f32 {
        self.inner.horizontal_kern(left, right, self.size).unwrap_or(0.0) * self.scale
    }

    /// Calls `f` with each glyph of one line and how far along the line it starts
    /// (in line heights), kerning included.
    pub(crate) fn for_each_glyph(&self, line: &str, mut f: impl FnMut(f32, &Glyph)) {
        let mut pen = 0.0;
        let mut previous = None;
        for c in line.chars() {
            let Some(glyph) = self.glyphs.get(&c) else { continue };
            if let Some(p) = previous {
                pen += self.kern(p, c);
            }
            previous = Some(c);
            f(pen, glyph);
            pen += glyph.advance;
        }
    }

    /// How wide one line is, in line heights.
    pub(crate) fn line_width(&self, line: &str) -> f32 {
        let mut width = 0.0;
        self.for_each_glyph(line, |at, glyph| width = at + glyph.advance);
        width
    }

    fn build_mesh(&self, content: &str, align: TextAlign) -> Result<Mesh, String> {
        let lines: Vec<&str> = content.lines().collect();
        let block_height = self.ascent - self.descent + (lines.len().max(1) - 1) as f32 * self.line_height;
        let top = block_height / 2.0;

        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        let normal = [0.0, 0.0, 1.0];

        for (index, line) in lines.iter().enumerate() {
            let baseline = top - self.ascent - index as f32 * self.line_height;
            let start = match align {
                TextAlign::Left => 0.0,
                TextAlign::Center => -self.line_width(line) / 2.0,
                TextAlign::Right => -self.line_width(line),
            };
            self.for_each_glyph(line, |at, glyph| {
                if glyph.max.x <= glyph.min.x {
                    return; //a space
                }
                let min = Vec2::new(start + at, baseline) + glyph.min;
                let max = Vec2::new(start + at, baseline) + glyph.max;
                let base = vertices.len() as u32;
                vertices.push(Vertex::new([min.x, min.y, 0.0], normal, [glyph.uv_min.x, glyph.uv_min.y]));
                vertices.push(Vertex::new([max.x, min.y, 0.0], normal, [glyph.uv_max.x, glyph.uv_min.y]));
                vertices.push(Vertex::new([max.x, max.y, 0.0], normal, [glyph.uv_max.x, glyph.uv_max.y]));
                vertices.push(Vertex::new([min.x, max.y, 0.0], normal, [glyph.uv_min.x, glyph.uv_max.y]));
                indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
            });
        }

        Mesh::new(&vertices, &indices)
    }
}

pub struct Text {
    content: String,
    align: TextAlign,
    pub(crate) font: FontId,
    pub(crate) mesh: Mesh,
    pub transform: Transform,
    pub color: Vec4,
    pub visible: bool,
    pub screen: bool,
}

impl Text {
    pub(crate) fn new(font_id: FontId, font: &Font, content: &str) -> Result<Self, String> {
        Ok(Self {
            content: content.to_string(),
            align: TextAlign::Center,
            font: font_id,
            mesh: font.build_mesh(content, TextAlign::Center)?,
            transform: Transform::new(),
            color: Vec4::ONE,
            visible: true,
            screen: false,
        })
    }

    pub(crate) fn rebuild(&mut self, font: &Font, content: &str, align: TextAlign) -> Result<(), String> {
        self.mesh = font.build_mesh(content, align)?;
        self.content = content.to_string();
        self.align = align;
        Ok(())
    }

    pub fn content(&self) -> &str {
        &self.content
    }

    pub fn align(&self) -> TextAlign {
        self.align
    }
}
