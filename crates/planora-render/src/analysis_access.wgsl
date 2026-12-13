// Fragment-Shader der Gruppe Zugänglichkeit (Stufe 6), hinter `access.wgsl` und
// `analysis.wgsl` (`analysis::analysis_group_source`); die Tiefenkarten zeichnet der
// `AccessDepthPass`, der mit dieser Gruppe entsteht.
@fragment
fn fs_analysis(input: AnalysisOut) -> @location(0) vec4<f32> {
    let p = params[input.slot];
    let n = face_normal(input.face, input.uv, input.world, input.normal);
    if clipped(input.world) {
        discard;
    }
    let shaded = lit(input.color.rgb, input.gloss, n, input.world);
    let a = access_pixel(input.world, n, p);
    let rgb = analysed_rgb(a, shaded, n, input.world, p);
    return vec4<f32>(mix(rgb, input.tint.rgb, input.tint.a), 1.0);
}
