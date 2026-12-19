struct VertexOutput {
    @builtin(position) clip_pos: vec4f,
    @location(0) uv: vec2f,
}

struct BoneUniforms {
    model: mat4x4f,
    z_bias: vec4f,
    bones: array<mat4x4f>,
}

@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var tex_sampler: sampler;
@group(1) @binding(0) var<uniform> projection_matrix: mat4x4f;
@group(2) @binding(0) var<storage, read> skin: BoneUniforms;

@vertex
fn vs_main(
    @location(0) pos: vec3f,
    @location(1) uv: vec2f,
    @location(2) bones: vec4u,
    @location(3) weights: vec4f,
) -> VertexOutput {
    let p = vec4f(pos, 1.0);
    let bone_count = arrayLength(&skin.bones);
    var out_pos = vec3f(0.0);
    var total = 0.0;

    for (var i = 0u; i < 4u; i = i + 1u) {
        let w = weights[i];
        let b = bones[i];
        if (w != 0.0 && b < bone_count) {
            out_pos = out_pos + (skin.bones[b] * p).xyz * w;
            total = total + w;
        }
    }

    if (total <= 0.0) {
        out_pos = (skin.model * p).xyz;
    }
    out_pos.z = out_pos.z + skin.z_bias.x;

    var output: VertexOutput;
    output.clip_pos = projection_matrix * vec4f(out_pos, 1.0);
    output.uv = uv;
    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4f {
    return textureSample(tex, tex_sampler, input.uv);
}
