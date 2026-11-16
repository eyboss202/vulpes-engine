//! Loading material textures from a project and caching decoded images.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use image::RgbaImage;
use vulpes_core::validate::check_texture_file;
use vulpes_core::{Material, ProjectPath, TextureSlot};

/// Largest texture dimension uploaded to the GPU; bigger images are
/// downscaled for the preview (the file on disk is untouched).
pub const MAX_PREVIEW_TEXTURE_SIZE: u32 = 2048;

/// Decoded images for each texture slot of a material, plus any errors.
#[derive(Debug, Clone, Default)]
pub struct MaterialTextures {
    images: HashMap<TextureSlotKey, Arc<RgbaImage>>,
    /// Problems found while loading, per slot (shown in the UI).
    pub errors: Vec<(TextureSlot, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct TextureSlotKey(u8);

fn key(slot: TextureSlot) -> TextureSlotKey {
    TextureSlotKey(match slot {
        TextureSlot::BaseColor => 0,
        TextureSlot::MetallicRoughness => 1,
        TextureSlot::Normal => 2,
        TextureSlot::Occlusion => 3,
        TextureSlot::Emissive => 4,
    })
}

impl MaterialTextures {
    /// The image for `slot`, if one is assigned and loaded.
    pub fn get(&self, slot: TextureSlot) -> Option<&Arc<RgbaImage>> {
        self.images.get(&key(slot))
    }

    /// Sets the image for `slot` (used by tests and generated textures).
    pub fn set(&mut self, slot: TextureSlot, image: Arc<RgbaImage>) {
        self.images.insert(key(slot), image);
    }

    /// Whether `other` holds the very same decoded images (by identity, as
    /// returned by a [`TextureCache`]) and the same errors. When true, GPU
    /// textures built from `self` are still valid.
    pub fn same_as(&self, other: &MaterialTextures) -> bool {
        self.errors == other.errors
            && self.images.len() == other.images.len()
            && self
                .images
                .iter()
                .all(|(k, a)| other.images.get(k).is_some_and(|b| Arc::ptr_eq(a, b)))
    }
}

#[derive(Debug, Clone)]
struct CacheEntry {
    modified: Option<SystemTime>,
    len: u64,
    result: Result<Arc<RgbaImage>, String>,
}

/// Cache of decoded texture images keyed by project path; entries are
/// reloaded when the file's size or modification time changes.
#[derive(Debug, Default)]
pub struct TextureCache {
    entries: HashMap<ProjectPath, CacheEntry>,
}

impl TextureCache {
    /// Loads (or returns cached) image data for `path` in the project at
    /// `root`.
    pub fn load(&mut self, root: &Path, path: &ProjectPath) -> Result<Arc<RgbaImage>, String> {
        let fs_path = path.to_fs(root);
        let meta = std::fs::metadata(&fs_path).ok();
        let modified = meta.as_ref().and_then(|m| m.modified().ok());
        let len = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        if let Some(e) = self.entries.get(path)
            && e.modified == modified
            && e.len == len
        {
            return e.result.clone();
        }
        let result = load_image(root, path);
        self.entries.insert(
            path.clone(),
            CacheEntry {
                modified,
                len,
                result: result.clone(),
            },
        );
        result
    }

    /// Loads every texture `material` references.
    pub fn load_material(&mut self, root: &Path, material: &Material) -> MaterialTextures {
        let mut out = MaterialTextures::default();
        for slot in TextureSlot::ALL {
            if let Some(path) = material.texture(slot) {
                match self.load(root, path) {
                    Ok(img) => out.set(slot, img),
                    Err(e) => out.errors.push((slot, e)),
                }
            }
        }
        out
    }
}

fn load_image(root: &Path, path: &ProjectPath) -> Result<Arc<RgbaImage>, String> {
    check_texture_file(root, path)?;
    let img = image::open(path.to_fs(root))
        .map_err(|e| format!("texture '{path}' could not be decoded: {e}"))?;
    let img = if img.width() > MAX_PREVIEW_TEXTURE_SIZE || img.height() > MAX_PREVIEW_TEXTURE_SIZE {
        img.resize(
            MAX_PREVIEW_TEXTURE_SIZE,
            MAX_PREVIEW_TEXTURE_SIZE,
            image::imageops::FilterType::Triangle,
        )
    } else {
        img
    };
    Ok(Arc::new(img.to_rgba8()))
}

/// Builds the mip chain of `image` (level 0 first) with a box filter.
pub fn mip_chain(image: &RgbaImage) -> Vec<RgbaImage> {
    let mut levels = vec![image.clone()];
    while let Some(last) = levels.last() {
        if last.width() == 1 && last.height() == 1 {
            break;
        }
        let w = (last.width() / 2).max(1);
        let h = (last.height() / 2).max(1);
        let next = image::imageops::resize(last, w, h, image::imageops::FilterType::Triangle);
        levels.push(next);
    }
    levels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mip_chain_ends_at_one_pixel() {
        let img = RgbaImage::new(16, 4);
        let chain = mip_chain(&img);
        let sizes: Vec<_> = chain.iter().map(|i| (i.width(), i.height())).collect();
        assert_eq!(sizes, vec![(16, 4), (8, 2), (4, 1), (2, 1), (1, 1)]);
    }

    #[test]
    fn cache_reports_errors_and_reloads_changes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("assets")).unwrap();
        let p = ProjectPath::new("assets/t.png").unwrap();
        let mut cache = TextureCache::default();
        assert!(cache.load(root, &p).unwrap_err().contains("does not exist"));

        RgbaImage::from_pixel(2, 2, image::Rgba([10, 20, 30, 255]))
            .save(p.to_fs(root))
            .unwrap();
        let a = cache.load(root, &p).unwrap();
        assert_eq!(a.get_pixel(0, 0).0, [10, 20, 30, 255]);

        RgbaImage::from_pixel(4, 4, image::Rgba([1, 2, 3, 255]))
            .save(p.to_fs(root))
            .unwrap();
        let b = cache.load(root, &p).unwrap();
        assert_eq!(b.width(), 4, "changed file is reloaded");
    }

    #[test]
    fn same_as_detects_reloaded_images() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("assets")).unwrap();
        let p = ProjectPath::new("assets/t.png").unwrap();
        RgbaImage::from_pixel(2, 2, image::Rgba([1, 1, 1, 255]))
            .save(p.to_fs(root))
            .unwrap();
        let mut m = Material::new("x");
        m.base_color_texture = Some(p.clone());
        let mut cache = TextureCache::default();
        let first = cache.load_material(root, &m);
        assert!(first.same_as(&cache.load_material(root, &m)), "cached");

        RgbaImage::from_pixel(3, 3, image::Rgba([2, 2, 2, 255]))
            .save(p.to_fs(root))
            .unwrap();
        assert!(
            !first.same_as(&cache.load_material(root, &m)),
            "file changed"
        );

        std::fs::remove_file(p.to_fs(root)).unwrap();
        let missing = cache.load_material(root, &m);
        assert!(!first.same_as(&missing), "error appeared");
        assert!(missing.same_as(&cache.load_material(root, &m)));
    }

    #[test]
    fn load_material_collects_errors() {
        let dir = tempfile::tempdir().unwrap();
        let mut m = Material::new("x");
        m.normal_texture = Some(ProjectPath::new("assets/missing.png").unwrap());
        let tex = TextureCache::default().load_material(dir.path(), &m);
        assert_eq!(tex.errors.len(), 1);
        assert_eq!(tex.errors[0].0, TextureSlot::Normal);
        assert!(tex.get(TextureSlot::Normal).is_none());
    }
}
