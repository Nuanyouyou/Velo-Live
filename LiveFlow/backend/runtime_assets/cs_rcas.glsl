// AMD FidelityFX RCAS (Robust Contrast Adaptive Sharpening) - LiveFlow 电竞清晰度着色器
// 挂载于 SCALED 阶段：5-tap 十字邻域 + 动态压缩噪点抑制 + 防振铃限幅，不占显卡 Tensor Cores。

//!PARAM SHARPNESS
//!TYPE float
//!MINIMUM 0.0
//!MAXIMUM 1.0
0.85

//!HOOK SCALED
//!BIND HOOKED
//!DESC [CS_FidelityFX_RCAS]
//!WHEN SHARPNESS

vec4 hook() {
    vec3 b = HOOKED_texOff(vec2( 0.0, -1.0)).rgb;
    vec3 d = HOOKED_texOff(vec2(-1.0,  0.0)).rgb;
    vec3 e = HOOKED_texOff(vec2( 0.0,  0.0)).rgb;
    vec3 f = HOOKED_texOff(vec2( 1.0,  0.0)).rgb;
    vec3 h = HOOKED_texOff(vec2( 0.0,  1.0)).rgb;

    float bL = b.b * 0.5 + (b.r * 0.5 + b.g);
    float dL = d.b * 0.5 + (d.r * 0.5 + d.g);
    float eL = e.b * 0.5 + (e.r * 0.5 + e.g);
    float fL = f.b * 0.5 + (f.r * 0.5 + f.g);
    float hL = h.b * 0.5 + (h.r * 0.5 + h.g);

    float nz = 0.25 * (bL + dL + fL + hL) - eL;
    float maxL = max(max(max(bL, dL), max(eL, fL)), hL);
    float minL = min(min(min(bL, dL), min(eL, fL)), hL);
    nz = clamp(abs(nz) / max(maxL - minL, 1e-5), 0.0, 1.0);
    nz = -0.5 * nz + 1.0;

    vec3 mn4 = min(min(b, d), min(f, h));
    vec3 mx4 = max(max(b, d), max(f, h));

    vec3 hitMin = min(mn4, e) / max(4.0 * mx4, vec3(1e-5));
    vec3 hitMax = (1.0 - max(mx4, e)) / min(4.0 * mn4 - 4.0, vec3(-1e-5));
    vec3 lobeRGB = max(-hitMin, hitMax);
    float maxLobe = max(lobeRGB.r, max(lobeRGB.g, lobeRGB.b));
    float lobe = max(-0.25, min(maxLobe, 0.0)) * SHARPNESS * nz;

    vec3 outRGB = (lobe * (b + d + f + h) + e) / (4.0 * lobe + 1.0);
    return vec4(clamp(outRGB, 0.0, 1.0), 1.0);
}
