cbuffer UiCB : register(b0)
{
    float4 u_vp;          // (win_w, win_h, reg_w, reg_h)
    float4 u_clip_box;    // (cx, cy, hx, hy) in device px
    float4 u_clip_params; // (radius_px, active_flag, dpi_scale, 0)
};

Texture2D    u_tex      : register(t0);
Texture2D    u_backdrop : register(t1);
SamplerState u_samp     : register(s0);

struct VSIn
{
    float2 pos : POSITION;
    float2 uv  : TEXCOORD0;
    float4 col : COLOR0;
    float4 ext : TEXCOORD1;
    float4 aux : TEXCOORD2;
};

struct PSIn
{
    float4 pos : SV_Position;
    float2 uv  : TEXCOORD0;
    float4 col : COLOR0;
    float4 ext : TEXCOORD1;
    float4 aux : TEXCOORD2;
};

PSIn VSUi(VSIn v)
{
    PSIn o;
    float ndc_x = (v.pos.x / u_vp.x) * 2.0 - 1.0;
    float ndc_y = 1.0 - (v.pos.y / u_vp.y) * 2.0;
    o.pos = float4(ndc_x, ndc_y, 0.0, 1.0);
    o.uv  = v.uv;
    o.col = v.col;
    o.ext = v.ext;
    o.aux = v.aux;
    return o;
}

float3 sampleBackdrop(float2 winPx, float lod)
{
    float2 uv = clamp(winPx / max(u_vp.zw, 1.0), 0.0, 1.0);
    return u_backdrop.SampleLevel(u_samp, uv, clamp(lod, 0.0, 5.0)).rgb;
}

float sdRoundBox(float2 p, float2 b, float r)
{
    float rr = min(r, min(b.x, b.y));
    float2 q = abs(p) - (b - rr);
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - rr;
}

float2 sdRoundBoxGrad(float2 p, float2 b, float r)
{
    const float eps = 0.5;
    float dx = sdRoundBox(p + float2(eps, 0.0), b, r) - sdRoundBox(p - float2(eps, 0.0), b, r);
    float dy = sdRoundBox(p + float2(0.0, eps), b, r) - sdRoundBox(p - float2(0.0, eps), b, r);
    float2 g = float2(dx, dy);
    float len = length(g);
    return (len > 1e-4) ? (g / len) : float2(0.0, 1.0);
}

float4 PSUi(PSIn i) : SV_Target
{
    float mode = i.ext.w;
    float s = max(u_clip_params.z, 0.5);
    float4 out_c;

    if (mode < 0.5)
    {
        // Mode 0: premultiplied BGRA sprite / 9-slice / tinted mask
        float4 t = u_tex.Sample(u_samp, i.uv);
        out_c = float4(t.rgb * i.col.rgb * i.col.a, t.a * i.col.a);
    }
    else if (mode < 1.5)
    {
        // Mode 1: R8 DirectWrite text alpha mask
        float cov = u_tex.Sample(u_samp, i.uv).r;
        float a = cov * i.col.a;
        out_c = float4(i.col.rgb * a, a);
    }
    else if (mode < 2.5)
    {
        // Mode 2: analytic AA round-cap capsule segment
        float px = abs(i.uv.x) - i.ext.x;
        float d  = length(float2(max(px, 0.0), i.uv.y)) - i.ext.y;
        float aa = saturate(0.5 - d);
        float a  = aa * i.col.a;
        out_c = float4(i.col.rgb * a, a);
    }
    else if (mode < 3.5)
    {
        // Mode 3: solid / vertex-gradient polygon / area fill
        float a = i.col.a;
        out_c = float4(i.col.rgb * a, a);
    }
    else if (mode < 4.5)
    {
        // Mode 4: analytic radial glow, uv in [-1, 1]
        float dist = length(i.uv);
        float f = saturate(1.0 - dist);
        float g = f * f * (0.45 + 0.55 * f);
        float a = g * i.col.a;
        out_c = float4(i.col.rgb * a, a);
    }
    else if (mode < 5.5)
    {
        // Mode 5: analytic AA circular arc with round caps (ext.x = R, ext.y = half_stroke, ext.z = half_sweep)
        float2 p = float2(i.uv.x, abs(i.uv.y));
        float2 sc = float2(sin(i.ext.z), cos(i.ext.z));
        float d;
        if (sc.y * p.y > sc.x * p.x)
        {
            d = length(p - i.ext.x * float2(sc.y, sc.x)) - i.ext.y;
        }
        else
        {
            d = abs(length(p) - i.ext.x) - i.ext.y;
        }
        float aa = saturate(0.5 - d);
        float a = aa * i.col.a;
        out_c = float4(i.col.rgb * a, a);
    }
    else if (mode < 6.5)
    {
        // Mode 6: Curved-Lens Refractive Liquid Glass Box / Pill / Circle / Carved Well
        float2 p = i.uv;
        float2 b = i.ext.xy;
        float r = i.ext.z;
        float kind = i.aux.x;    // 0 = convex glass, 1 = jewel crystal, 2 = concave carved well
        float hover = i.aux.y;
        bool isDark = i.aux.z > 0.5;
        float tintMix = saturate(i.aux.w);

        float d = sdRoundBox(p, b, r);
        float inside = saturate(0.5 - d);

        if (kind < 1.5)
        {
            bool isJewel = kind > 0.5;
            float2 sp = p - float2(0.0, 2.0 * s);
            float sdist = max(sdRoundBox(sp, b, r), 0.0);
            float shadowA = exp(-(sdist * sdist) / (10.5 * s * s)) * smoothstep(10.0 * s, 3.5 * s, sdist) * (isDark ? 0.38 : 0.16) * (1.0 - inside) * i.col.a;
            float glowA = isJewel ? (exp(-pow(max(d, 0.0) / (4.2 * s), 1.65)) * smoothstep(12.5 * s, 4.5 * s, max(d, 0.0)) * 0.25 * (1.0 - inside) * i.col.a) : 0.0;

            if (inside <= 0.001)
            {
                float outA = saturate(shadowA + glowA * (1.0 - shadowA));
                out_c = float4(i.col.rgb * glowA, outA);
            }
            else
            {
                float depthIn = max(-d, 0.0);
                float bezel = max(min(min(b.x, b.y) * 0.55, 11.0 * s), 1.0);
                float t = saturate(depthIn / bezel);
                float slope = (1.0 - t);
                slope = slope * slope * (3.0 - 2.0 * slope);
                float2 n = sdRoundBoxGrad(p, b, r);

                float bend = (isJewel ? 11.0 : 9.5) * s;
                float2 samplePx = i.pos.xy - n * (slope * bend);
                float disp = 1.6 * slope * s;
                float lod = lerp(1.15, 2.05, t);
                float3 bg;
                bg.r = sampleBackdrop(samplePx + n * disp, lod).r;
                bg.g = sampleBackdrop(samplePx, lod).g;
                bg.b = sampleBackdrop(samplePx - n * disp, lod).b;

                float3 baseCol;
                if (isJewel)
                {
                    float edgeDepth = lerp(0.86, 1.0, t);
                    float3 jewelCol = i.col.rgb * lerp(1.18, 0.88, t);
                    baseCol = lerp(bg, jewelCol, tintMix * edgeDepth);
                }
                else
                {
                    baseCol = lerp(bg, i.col.rgb, tintMix);
                }

                float yNorm = clamp(p.y / max(b.y, 1.0), -1.0, 1.0);
                float dome = smoothstep(0.18, -0.95, yNorm);
                float domeStrength = isJewel ? (0.28 + 0.10 * hover) : (isDark ? (0.11 + 0.09 * hover) : (0.34 + 0.12 * hover));
                baseCol += float3(1.0, 0.99, 0.98) * (dome * dome * domeStrength);

                float2 lightDir = normalize(float2(-0.62, -0.78));
                float rimW = max(1.45 * s, 1.0);
                float rimBand = exp(-pow(depthIn / rimW, 2.0));
                float topSpec = pow(saturate(dot(-n, lightDir) * 0.5 + 0.5), 2.4);
                float botBounce = pow(saturate(dot(-n, -lightDir) * 0.5 + 0.5), 2.8);
                float topI = isJewel ? (0.52 + 0.18 * hover) : (isDark ? (0.34 + 0.22 * hover) : (0.85 + 0.15 * hover));
                float botI = isJewel ? 0.30 : (isDark ? (0.14 + 0.08 * hover) : 0.42);
                float3 botCol = isJewel ? lerp(i.col.rgb, float3(1.0, 1.0, 1.0), 0.45) : float3(1.0, 0.98, 0.96);

                baseCol += float3(1.0, 0.99, 0.98) * (rimBand * topSpec * topI);
                baseCol += botCol * (rimBand * botBounce * botI);

                float innerLine = exp(-pow(max(depthIn - rimW * 1.1, 0.0) / max(1.2 * s, 0.8), 2.0)) * (isDark ? 0.16 : 0.06);
                baseCol = saturate(baseCol - innerLine);

                float a = inside * i.col.a;
                float outA = saturate(a + max(shadowA, glowA) * (1.0 - a));
                float3 premul = baseCol * a + i.col.rgb * glowA * (1.0 - a);
                out_c = float4(premul, outA);
            }
        }
        else
        {
            // Kind 2: Concave Carved Glass Well / Trough
            float glowA = (hover > 0.01) ? (exp(-pow(max(d, 0.0) / (3.0 * s), 1.65)) * smoothstep(8.0 * s, 2.5 * s, max(d, 0.0)) * 0.24 * hover * (1.0 - inside) * i.col.a) : 0.0;
            if (inside <= 0.001)
            {
                out_c = float4(i.col.rgb * glowA, glowA);
            }
            else
            {
                float depthIn = max(-d, 0.0);
                float2 n = sdRoundBoxGrad(p, b, r);
                float3 bg = sampleBackdrop(i.pos.xy + n * (2.5 * s), 2.5);
                float3 baseCol = lerp(bg, i.col.rgb, tintMix);

                float topShade = exp(-depthIn / (3.2 * s)) * saturate(dot(n, float2(0.0, -1.0)) * 0.7 + 0.3) * (isDark ? 0.40 : 0.14);
                baseCol *= (1.0 - topShade);

                float rimW = max(1.25 * s, 0.9);
                float rimBand = exp(-pow(depthIn / rimW, 2.0));
                float botCatch = saturate(dot(n, float2(0.0, 1.0)) * 0.65 + 0.35);
                baseCol += float3(1.0, 0.99, 0.98) * (rimBand * botCatch * (isDark ? 0.15 : 0.60));

                if (hover > 0.01)
                {
                    baseCol += i.col.rgb * (rimBand * hover * 0.55);
                }

                float a = inside * i.col.a;
                float outA = saturate(a + glowA * (1.0 - a));
                float3 premul = saturate(baseCol) * a + i.col.rgb * glowA * (1.0 - a);
                out_c = float4(premul, outA);
            }
        }
    }
    else if (mode < 7.5)
    {
        // Mode 7: 3D Ray-Shaded Refractive Glass Orb / Sphere
        float2 p = i.uv;
        float R = max(i.ext.x, 1.0);
        bool isJewel = i.ext.y > 0.5;
        bool isDark = i.ext.z > 0.5;
        float hover = i.aux.x;

        float dist = length(p) - R;
        float inside = saturate(0.5 - dist);
        float2 sp = p - float2(0.0, 1.6 * s);
        float sdist = max(length(sp) - R, 0.0);
        float shadowA = exp(-(sdist * sdist) / (7.0 * s * s)) * smoothstep(8.5 * s, 3.0 * s, sdist) * (isDark ? 0.46 : 0.20) * (1.0 - inside) * i.col.a;
        float glowA = isJewel ? (exp(-pow(max(dist, 0.0) / (3.0 * s), 1.7)) * smoothstep(9.0 * s, 3.0 * s, max(dist, 0.0)) * 0.40 * (1.0 - inside) * i.col.a) : 0.0;

        if (inside <= 0.001)
        {
            float outA = saturate(shadowA + glowA * (1.0 - shadowA));
            out_c = float4(i.col.rgb * glowA, outA);
        }
        else
        {
            float2 pn = p / R;
            float r2 = dot(pn, pn);
            float nz = sqrt(max(1.0 - r2, 0.0));
            float3 N = normalize(float3(pn, nz));
            float3 L = normalize(float3(-0.52, -0.68, 0.52));

            float3 bg = sampleBackdrop(i.pos.xy - N.xy * (R * 0.42), 1.0);
            float3 baseCol = lerp(bg, i.col.rgb, isJewel ? 0.86 : (isDark ? 0.72 : 0.82));

            float specTight = pow(saturate(dot(N, L)), 24.0) * (0.85 + 0.15 * hover);
            float specDome = pow(saturate(dot(N, L)), 3.5) * 0.26;
            float caustic = pow(saturate(dot(N, -L)), 3.2) * (isJewel ? 0.45 : 0.30);
            float fresnel = pow(1.0 - nz, 2.2) * (isDark ? 0.42 : 0.65);

            float3 c = baseCol
                + float3(1.0, 0.99, 0.98) * (specTight + specDome + fresnel * 0.55)
                + lerp(i.col.rgb, float3(1.0, 1.0, 1.0), 0.5) * caustic;
            float rimShade = smoothstep(0.65, 1.0, length(pn)) * (isDark ? 0.22 : 0.08);
            c = saturate(c - rimShade * 0.3);

            float a = inside * i.col.a;
            float outA = saturate(a + max(shadowA, glowA) * (1.0 - a));
            float3 premul = c * a + i.col.rgb * glowA * (1.0 - a);
            out_c = float4(premul, outA);
        }
    }
    else if (mode > 8.5)
    {
        // Mode 9: flat AA rounded box
        float a = saturate(0.5 - sdRoundBox(i.uv, i.ext.xy, i.ext.z)) * i.col.a;
        out_c = float4(i.col.rgb * a, a);
    }
    else
    {
        // Mode 8: Volumetric Cylindrical Liquid Energy Tube (aux.x < 0.5) & Luminous Arc (aux.x >= 0.5)
        if (i.aux.x < 0.5)
        {
            float2 p = i.uv;
            float2 b = i.ext.xy;
            float r = i.ext.z;
            float d = sdRoundBox(p, b, r);
            float inside = saturate(0.5 - d);
            float glowA = exp(-pow(max(d, 0.0) / (3.0 * s), 1.7)) * smoothstep(9.0 * s, 3.0 * s, max(d, 0.0)) * 0.30 * (1.0 - inside) * i.col.a;

            if (inside <= 0.001)
            {
                out_c = float4(i.col.rgb * glowA, glowA);
            }
            else
            {
                float yNorm = clamp(p.y / max(b.y, 1.0), -1.0, 1.0);
                float ridge = exp(-pow((yNorm + 0.42) / 0.36, 2.0)) * 0.42;
                float botBounce = exp(-pow((yNorm - 0.55) / 0.38, 2.0)) * 0.20;
                float3 c = saturate(i.col.rgb * (0.92 + botBounce) + float3(1.0, 0.98, 0.96) * ridge);
                float a = inside * i.col.a;
                float outA = saturate(a + glowA * (1.0 - a));
                out_c = float4(c * a + i.col.rgb * glowA * (1.0 - a), outA);
            }
        }
        else
        {
            float2 p = float2(i.uv.x, abs(i.uv.y));
            float2 sc = float2(sin(i.ext.z), cos(i.ext.z));
            float d;
            if (sc.y * p.y > sc.x * p.x)
            {
                d = length(p - i.ext.x * float2(sc.y, sc.x)) - i.ext.y;
            }
            else
            {
                d = abs(length(p) - i.ext.x) - i.ext.y;
            }
            float inside = saturate(0.5 - d);
            float glowA = exp(-pow(max(d, 0.0) / (3.6 * s), 1.7)) * smoothstep(10.5 * s, 3.5 * s, max(d, 0.0)) * 0.40 * (1.0 - inside) * i.col.a;
            float rOff = clamp((length(p) - i.ext.x) / max(i.ext.y, 0.5), -1.0, 1.0);
            float cyl = exp(-pow(rOff * 1.4, 2.0)) * 0.35;
            float3 c = saturate(i.col.rgb + float3(1.0, 0.99, 0.98) * cyl);
            float a = inside * i.col.a;
            float outA = saturate(a + glowA * (1.0 - a));
            out_c = float4(c * a + i.col.rgb * glowA * (1.0 - a), outA);
        }
    }

    if (u_clip_params.y > 0.5)
    {
        float r = u_clip_params.x;
        float2 q = abs(i.pos.xy - u_clip_box.xy) - (u_clip_box.zw - r);
        float cd = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
        out_c *= saturate(0.5 - cd);
    }

    out_c.a = saturate(out_c.a);
    out_c.rgb = min(saturate(out_c.rgb), out_c.aaa);
    return out_c;
}
