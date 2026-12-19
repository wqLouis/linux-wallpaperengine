//! GPU uniform buffer layout and per-frame value population.
//!
//! Parses shader uniform declarations into an [`UniformLayout`] (offsets and
//! sizes), then fills and uploads the buffer each frame with system values
//! (time, projection, cursor) and material constants.


use crate::scene::loader::shader::{align_up, type_align, type_size};
use crate::collections::{Map, new_map};

#[derive(Debug, Clone)]
pub struct UniformLayout {
    offsets: Map<String, (u64, u64)>,
    total_size: u64,
}

impl UniformLayout {
    pub fn new(decls: &[(String, String)]) -> Self {
        let mut offsets = new_map();
        let mut offset: u64 = 0;

        for (name, ty) in decls {
            offset = align_up(offset, type_align(ty));
            let size = type_size(ty);
            offsets.insert(name.clone(), (offset, size));
            offset += size;
        }

        let total_size = align_up(offset, 16).max(16);
        UniformLayout {
            offsets,
            total_size,
        }
    }

    pub fn total_size(&self) -> u64 {
        self.total_size
    }

    /// Byte offset of `name` if it exists in the layout with exact `expected_size`.
    pub fn offset_of(&self, name: &str, expected_size: u64) -> Option<usize> {
        let &(off, size) = self.offsets.get(name)?;
        (size == expected_size).then_some(off as usize)
    }

    /// Write a value into the uniform buffer at the offset for `name`.
    /// Returns false if `name` is not in the layout (no-op for optional uniforms).
    fn write(&self, buf: &mut [u8], name: &str, data: &[u8]) -> bool {
        if let Some(&(off, size)) = self.offsets.get(name) {
            let end = off as usize + size as usize;
            if end <= buf.len() && data.len() == size as usize {
                buf[off as usize..end].copy_from_slice(data);
                return true;
            }
        }
        false
    }

    pub fn write_f32(&self, buf: &mut [u8], name: &str, value: f32) -> bool {
        self.write(buf, name, &value.to_le_bytes())
    }

    pub fn write_vec2(&self, buf: &mut [u8], name: &str, value: [f32; 2]) -> bool {
        self.write(buf, name, bytemuck::bytes_of(&value))
    }

    pub fn write_vec3(&self, buf: &mut [u8], name: &str, value: [f32; 3]) -> bool {
        self.write(buf, name, bytemuck::bytes_of(&value))
    }

    pub fn write_vec4(&self, buf: &mut [u8], name: &str, value: [f32; 4]) -> bool {
        self.write(buf, name, bytemuck::bytes_of(&value))
    }

    /// Write a mat4 in column-major order (GLSL convention).
    pub fn write_mat4(&self, buf: &mut [u8], name: &str, value: &[[f32; 4]; 4]) -> bool {
        self.write(buf, name, bytemuck::bytes_of(value))
    }

    fn write_all_defaults(&self, buf: &mut [u8]) {
        buf.fill(0);
    }

    /// Pre-bake all static effect uniforms (identity matrices, texture
    /// resolutions, and material constants) into `buf` once at load time.
    pub fn populate_static_params(
        &self,
        buf: &mut [u8],
        constants: &Map<String, serde_json::Value>,
        material_keys: &Map<String, String>,
        tex_resolutions: &Map<String, [f32; 4]>,
    ) {
        self.write_all_defaults(buf);

        let identity: [[f32; 4]; 4] = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        self.write_mat4(buf, "g_ModelViewProjectionMatrix", &identity);
        self.write_mat4(buf, "g_EffectTextureProjectionMatrix", &identity);
        self.write_mat4(buf, "g_EffectTextureProjectionMatrixInverse", &identity);

        for (name, res) in tex_resolutions {
            self.write_vec4(buf, name, *res);
        }

        for (material_key, value) in constants {
            let uniform_name = material_keys
                .get(material_key)
                .map(String::as_str)
                .unwrap_or(material_key.as_str());

            // Resolve scene values that have a script/value wrapper:
            //   {"script": "...", "value": <inner>}  →  <inner>
            let value = match value {
                serde_json::Value::Object(obj) => obj.get("value").unwrap_or(value),
                _ => value,
            };

            match value {
                serde_json::Value::Number(n) => {
                    if let Some(v) = n.as_f64() {
                        let _ = self.write_f32(buf, uniform_name, v as f32);
                    }
                }
                serde_json::Value::String(s) => {
                    let mut parts = [0.0f32; 4];
                    let mut count = 0usize;
                    for p in s.split_whitespace() {
                        if let Ok(v) = p.parse::<f32>() {
                            if count == 4 {
                                count = 5;
                                break;
                            }
                            parts[count] = v;
                            count += 1;
                        }
                    }
                    match count {
                        2 => {
                            let _ = self.write_vec2(buf, uniform_name, [parts[0], parts[1]]);
                        }
                        3 => {
                            let _ = self.write_vec3(
                                buf,
                                uniform_name,
                                [parts[0], parts[1], parts[2]],
                            );
                        }
                        4 => {
                            let _ = self.write_vec4(buf, uniform_name, parts);
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }

    pub fn populate_effect_params(
        &self,
        buf: &mut [u8],
        constants: &Map<String, serde_json::Value>,
        material_keys: &Map<String, String>,
        time: f32,
        projection: &[[f32; 4]; 4],
        sys: &SystemUniforms,
    ) {
        self.populate_static_params(buf, constants, material_keys, &sys.tex_resolutions);

        self.write_f32(buf, "g_Time", time);
        self.write_mat4(buf, "g_ModelViewProjectionMatrix", projection);
        self.write_mat4(buf, "g_EffectTextureProjectionMatrix", projection);

        self.write(
            buf,
            "g_Screen",
            bytemuck::bytes_of(&[
                sys.screen_resolution[0] as f32,
                sys.screen_resolution[1] as f32,
                sys.screen_resolution[0] as f32 / sys.screen_resolution[1] as f32,
            ]),
        );

        self.write_vec2(buf, "g_ParallaxPosition", sys.cursor_position);
    }
}

pub struct SystemUniforms {
    pub screen_resolution: [u32; 2],
    pub tex_resolutions: Map<String, [f32; 4]>,
    /// Normalized cursor position in [0, 1] range, (0,0) = top-left (UV space)
    pub cursor_position: [f32; 2],
}

impl SystemUniforms {
    #[cfg(test)]
    pub fn with_resolution(res: [u32; 2]) -> Self {
        SystemUniforms {
            screen_resolution: res,
            tex_resolutions: new_map(),
            cursor_position: [0.0, 0.0],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_uniform_layout_waterwaves() {
        let decls = vec![
            ("g_Direction".to_string(), "float".to_string()),
            ("g_Exponent".to_string(), "float".to_string()),
            (
                "g_ModelViewProjectionMatrix".to_string(),
                "mat4".to_string(),
            ),
            ("g_Scale".to_string(), "float".to_string()),
            ("g_Speed".to_string(), "float".to_string()),
            ("g_Strength".to_string(), "float".to_string()),
            ("g_Texture1Resolution".to_string(), "vec4".to_string()),
            ("g_Time".to_string(), "float".to_string()),
        ];
        let layout = UniformLayout::new(&decls);
        let mut buf = vec![0u8; layout.total_size() as usize];
        let sys = SystemUniforms::with_resolution([1920, 1080]);

        layout.populate_effect_params(
            &mut buf,
            &new_map(),
            &new_map(),
            1.5,
            &[
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
            &sys,
        );

        assert!(layout.write_f32(&mut buf, "g_Speed", 5.0));
        assert!(layout.write_f32(&mut buf, "g_Time", 1.5));
        assert!(layout.write_mat4(
            &mut buf,
            "g_ModelViewProjectionMatrix",
            &[
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ]
        ));
    }
}
