// hyperglass.hlsl - Liquid HyperGlass shader for ISLEit
// Optical refraction (IOR 1.5), Jimenez 13-tap mip frost, chromatic dispersion,
// adaptive specular rim, soft outer drop shadow, and seamless Notch <-> Floating morph.

cbuffer GlassCB : register(b0)
{
    float4 uWin;     // xy: window size px, zw: region texture size px
    float4 uReg;     // xy: crop origin in desktop px, zw: desktop texture size px
    float4 uShape;   // xy: half-size CSS px, z: corner radius CSS px, w: dpi scale
    float4 uOptics;  // x: depth, y: bezel ratio, z: max bezel CSS px, w: zoom
    float4 uFrost;   // x: dispersion, y: blur sigma CSS px, z: saturation, w: luminance
    float4 uRim;     // x: contrast, y: rim gain, z: rim width CSS px, w: inner shade
    float4 uShadow;  // x: light angle deg, y: shadow opacity, z: shadow offset Y CSS px, w: shadow spread CSS px
    float4 uTint;    // rgb: tint color, a: tint alpha
    float4 uSub;     // xy: shape center offset from window center (device px), z: notch_factor (0=floating, 1=notch), w: opacity
    float4 uPass;    // down pass: xy src texel size, zw output size px. glass pass: x beam phase, y beam strength, z solid look
    float4 uGlow;    // rgb: silhouette glow color (0..1), w: enabled/strength (0=off, 1=on)
    float4 uCorners; // corner radii CSS px: top left, top right, bottom right, bottom left
    float4 uWall;    // xy: screen edge it is bonded to (-1 left/top, 1 right/bottom, 0 none), z: outline point count (0 = rounded box)
    float4 uBorder;  // rgb: border color, a: border width CSS px
};

cbuffer OutlineCB : register(b1)
{
    float4 uPoints[80]; // two outline points each, CSS px from the shape center
};

static const float IOR = 1.5;
static const float3 LUMA_W = float3(0.2126, 0.7152, 0.0722);
static const float MAX_LOD = 7.0;

Texture2D<float4> tSrc : register(t0);
SamplerState sLin : register(s0);

struct VSOut
{
    float4 pos : SV_Position;
    float2 uv  : TEXCOORD0;
};

VSOut VSFull(uint id : SV_VertexID)
{
    VSOut o;
    float2 uv = float2((id << 1) & 2, id & 2);
    o.uv = uv;
    o.pos = float4(uv * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0);
    return o;
}

float4 PSCrop(VSOut i) : SV_Target
{
    float2 px = uReg.xy + i.uv * uWin.zw;
    float2 uv = clamp(px / max(uReg.zw, 1.0), 0.0, 1.0);
    return float4(tSrc.SampleLevel(sLin, uv, 0).rgb, 1.0);
}

// 13-tap Jimenez downsample for smooth Gaussian-equivalent frost pyramid
float4 PSDown(VSOut i) : SV_Target
{
    float2 d = uPass.xy;
    float2 uv = i.uv;

    float3 a = tSrc.SampleLevel(sLin, uv + float2(-2.0, -2.0) * d, 0).rgb;
    float3 b = tSrc.SampleLevel(sLin, uv + float2( 0.0, -2.0) * d, 0).rgb;
    float3 c = tSrc.SampleLevel(sLin, uv + float2( 2.0, -2.0) * d, 0).rgb;
    float3 e = tSrc.SampleLevel(sLin, uv + float2(-1.0, -1.0) * d, 0).rgb;
    float3 f = tSrc.SampleLevel(sLin, uv + float2( 1.0, -1.0) * d, 0).rgb;
    float3 g = tSrc.SampleLevel(sLin, uv + float2(-2.0,  0.0) * d, 0).rgb;
    float3 h = tSrc.SampleLevel(sLin, uv, 0).rgb;
    float3 k = tSrc.SampleLevel(sLin, uv + float2( 2.0,  0.0) * d, 0).rgb;
    float3 l = tSrc.SampleLevel(sLin, uv + float2(-1.0,  1.0) * d, 0).rgb;
    float3 m = tSrc.SampleLevel(sLin, uv + float2( 1.0,  1.0) * d, 0).rgb;
    float3 n = tSrc.SampleLevel(sLin, uv + float2(-2.0,  2.0) * d, 0).rgb;
    float3 o = tSrc.SampleLevel(sLin, uv + float2( 0.0,  2.0) * d, 0).rgb;
    float3 p = tSrc.SampleLevel(sLin, uv + float2( 2.0,  2.0) * d, 0).rgb;

    float3 sum = h * 0.125;
    sum += (e + f + l + m) * 0.125;
    sum += (b + g + k + o) * 0.0625;
    sum += (a + c + n + p) * 0.03125;
    return float4(saturate(sum), 1.0);
}

float2 outlinePoint(uint i)
{
    float4 pair = uPoints[i >> 1];
    return (i & 1) ? pair.zw : pair.xy;
}

// Distance to the free-form outline used while the island is dragged, bent or morphing.
// Returns (distance, outward direction).
float3 sdOutline(float2 p)
{
    uint count = (uint)uWall.z;
    float best = 1e12;
    float2 toP = float2(0.0, 1.0);
    float side = 1.0;
    float2 a = outlinePoint(count - 1);
    [loop] for (uint i = 0; i < count; i++)
    {
        float2 b = outlinePoint(i);
        float2 e = a - b;
        float2 w = p - b;
        float2 d = w - e * saturate(dot(w, e) / max(dot(e, e), 1e-8));
        float dd = dot(d, d);
        if (dd < best) { best = dd; toP = d; }
        bool3 c = bool3(p.y >= b.y, p.y < a.y, e.x * w.y > e.y * w.x);
        if (all(c) || !any(c)) side = -side;
        a = b;
    }
    float len = sqrt(best);
    return float3(side * len, (len > 1e-3) ? (toP / len) * side : float2(0.0, 1.0));
}

// Rounded box with its own radius per corner, so the corners on a screen edge can be square.
float sdBox(float2 p)
{
    float2 pick = (p.x < 0.0) ? uCorners.xw : uCorners.yz;
    float r = min((p.y < 0.0) ? pick.x : pick.y, min(uShape.x, uShape.y));
    float2 q = abs(p) - (uShape.xy - r);
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}

float sdIsland(float2 p)
{
    return (uWall.z > 0.5) ? sdOutline(p).x : sdBox(p);
}

float2 sdIslandGrad(float2 p)
{
    if (uWall.z > 0.5) return sdOutline(p).yz;
    const float eps = 0.5;
    float2 g = float2(
        sdBox(p + float2(eps, 0.0)) - sdBox(p - float2(eps, 0.0)),
        sdBox(p + float2(0.0, eps)) - sdBox(p - float2(0.0, eps)));
    float len = length(g);
    return (len > 1e-4) ? (g / len) : float2(0.0, 1.0);
}

// 0 at a screen edge the island is bonded to, 1 from `range` px inside it.
float bondMask(float2 p, float range)
{
    float2 d = uShape.xy - uWall.xy * p;
    float2 m = lerp(float2(1.0, 1.0), smoothstep(0.0, range, d), abs(uWall.xy) * saturate(uSub.z));
    return m.x * m.y;
}

// Ported from libraries.dev BorderBeamKit (borderPathCoord): arc-length perimeter coordinate.
// Returns float3(s, d, P): s = clockwise arc length from top-center, d = distance inside, P = perimeter.
float3 borderPathCoord(float2 rel, float2 halfSize, float r)
{
    float ex = max(halfSize.x - r, 0.0);
    float ey = max(halfSize.y - r, 0.0);
    float arc = 0.5 * 3.14159265 * r;
    float P = max(4.0 * ex + 4.0 * ey + 4.0 * arc, 1.0);
    float halfPi = 0.5 * 3.14159265;
    float x = rel.x;
    float y = rel.y;
    float ax = abs(x);
    float ay = abs(y);

    if (ax > ex && ay > ey)
    {
        float2 k = float2((x >= 0.0) ? ex : -ex, (y >= 0.0) ? ey : -ey);
        float2 v = rel - k;
        float d = r - length(v);
        float a;
        float base;
        if (x >= 0.0 && y < 0.0)       { a = atan2(v.x, -v.y);  base = ex; }
        else if (x >= 0.0)             { a = atan2(v.y, v.x);   base = ex + arc + 2.0 * ey; }
        else if (y >= 0.0)             { a = atan2(-v.x, v.y);  base = 3.0 * ex + 2.0 * arc + 2.0 * ey; }
        else                           { a = atan2(-v.y, -v.x); base = 3.0 * ex + 3.0 * arc + 4.0 * ey; }
        return float3(base + r * clamp(a, 0.0, halfPi), d, P);
    }

    bool vertBand = (ax > ex) ? true : ((ay > ey) ? false : ((halfSize.x - ax) < (halfSize.y - ay)));
    if (vertBand)
    {
        if (x >= 0.0) return float3(ex + arc + (y + ey), halfSize.x - x, P);
        return float3(3.0 * ex + 3.0 * arc + 2.0 * ey + (ey - y), x + halfSize.x, P);
    }
    if (y < 0.0)
    {
        return float3((x >= 0.0) ? x : P + x, y + halfSize.y, P);
    }
    return float3(ex + 2.0 * arc + 2.0 * ey + (ex - x), halfSize.y - y, P);
}

float3 sampleFrost(float2 px, float lod)
{
    float2 uv = clamp(px / max(uWin.zw, 1.0), 0.0, 1.0);
    return tSrc.SampleLevel(sLin, uv, clamp(lod, 0.0, MAX_LOD)).rgb;
}

float4 PSGlass(VSOut i) : SV_Target
{
    if (uShape.x <= 1.0 || uShape.y <= 1.0 || uSub.w <= 0.001)
        return float4(0.0, 0.0, 0.0, 0.0);

    float s = max(uShape.w, 0.5);
    float2 winPx = i.pos.xy;
    float2 centerPx = uWin.xy * 0.5 + uSub.xy;
    float2 pCss = (winPx - centerPx) / s;

    float dist = sdIsland(pCss);

    // Anti-aliased coverage mask
    float aa = 0.75 / s;
    float inside = 1.0 - smoothstep(-aa, aa, dist);

    // Soft outer drop shadow + optional colored silhouette halo outside the glass pill
    float shadowAlpha = 0.0;
    if (uShadow.y > 0.001 && dist > -aa)
    {
        float2 sp = pCss - float2(0.0, uShadow.z);
        float sdist = max(sdIsland(sp), 0.0);
        float spread = max(uShadow.w, 1.0);
        float falloff = exp(-(sdist * sdist) / (0.35 * spread * spread));
        shadowAlpha = uShadow.y * falloff * (1.0 - inside) * uSub.w;
    }

    // A bonded edge (uSub.z = 1) gets no glow or rim, so it stays flush with the screen bezel
    float notchTopGlowMask = bondMask(pCss, 12.0);
    float notchTopRimMask = bondMask(pCss, 6.0);

    float outerGlowA = 0.0;
    if (uGlow.w > 0.001 && dist > -aa)
    {
        float gd = max(dist, 0.0);
        float halo = exp(-pow(gd / 7.5, 1.45));
        outerGlowA = halo * 0.58 * uGlow.w * notchTopGlowMask * (1.0 - inside) * uSub.w;
    }

    if (inside <= 0.001)
    {
        float outA = saturate(shadowAlpha + outerGlowA * (1.0 - shadowAlpha));
        float3 outRgb = uGlow.rgb * outerGlowA;
        return float4(outRgb, outA);
    }

    // Solid look: one opaque color with a hairline edge
    if (uPass.z > 0.5)
    {
        float edge = exp(-pow(max(-dist, 0.0) / 0.8, 2.0)) * 0.11 * notchTopRimMask;
        float ink = (dot(uTint.rgb, LUMA_W) < 0.5) ? 1.0 : 0.0;
        float sa = inside * uSub.w;
        if (uBorder.a > 0.01)
        {
            float stroke = smoothstep(-uBorder.a - aa, -uBorder.a + aa, dist) * bondMask(pCss, uBorder.a + 1.0);
            return float4(lerp(uTint.rgb, uBorder.rgb, stroke) * sa, saturate(sa + shadowAlpha * (1.0 - sa)));
        }
        return float4(lerp(uTint.rgb, float3(ink, ink, ink), edge) * sa, saturate(sa + shadowAlpha * (1.0 - sa)));
    }

    // Bezel refraction profile (squircle-like optical thickness along rim)
    float shortSide = min(uShape.x, uShape.y) * 2.0;
    float bezel = min(shortSide * uOptics.y, uOptics.z);
    bezel = max(bezel, 1.0);
    float depthIn = max(-dist, 0.0);
    float t = saturate(depthIn / bezel);

    // Smooth dome slope near edge, flat in center
    float slope = (1.0 - t);
    slope = slope * slope * (3.0 - 2.0 * slope);
    float2 normal2 = sdIslandGrad(pCss);

    // Snell-inspired displacement in CSS px
    float bendStrength = uOptics.x * (IOR - 1.0) * 18.0;
    float2 dispCss = -normal2 * (slope * bendStrength);

    // Subtle center lens zoom
    float zoom = max(uOptics.w, 0.5);
    float2 zoomedCss = pCss / zoom;
    float2 sampleBasePx = centerPx + (zoomedCss + dispCss) * s;

    // Frost mip level: slightly clearer right at the specular rim for crisp liquid refraction
    float sigmaDev = uFrost.y * s * lerp(0.55, 1.0, smoothstep(0.0, 1.0, t));
    float lod = (sigmaDev > 0.15) ? log2(max(1.0, 1.2 * sigmaDev)) : 0.0;

    // Chromatic dispersion along the rim
    float disp = uFrost.x * slope * 2.4 * s;
    float3 col;
    if (disp > 0.15)
    {
        col.r = sampleFrost(sampleBasePx + normal2 * disp, lod).r;
        col.g = sampleFrost(sampleBasePx, lod).g;
        col.b = sampleFrost(sampleBasePx - normal2 * disp, lod).b;
    }
    else
    {
        col = sampleFrost(sampleBasePx, lod);
    }

    // Color grading: saturation, contrast, luminance
    float luma = dot(col, LUMA_W);
    col = lerp(float3(luma, luma, luma), col, uFrost.z);
    col = (col - 0.5) * uRim.x + 0.5;
    col = saturate(col * uFrost.w);

    // Tint wash
    col = lerp(col, uTint.rgb, saturate(uTint.a));

    // Directional specular rim highlight + subtle inner dark line
    float angleRad = radians(uShadow.x);
    float2 lightDir = float2(cos(angleRad), sin(angleRad));
    float rimWidth = max(uRim.z, 0.6);
    float rimBand = exp(-pow(depthIn / rimWidth, 2.0));
    float specAlign = saturate(dot(-normal2, lightDir) * 0.5 + 0.5);
    float rimLight = rimBand * (0.35 + 0.65 * pow(specAlign, 2.2)) * uRim.y * notchTopRimMask;

    // Bottom edge subtle reflection + inner hairline shade
    float innerShade = exp(-pow(max(depthIn - rimWidth * 0.9, 0.0) / max(rimWidth * 1.4, 1.0), 2.0)) * uRim.w * notchTopRimMask;
    col = saturate(col + rimLight - innerShade * 0.35);

    // Optional luminous colored silhouette rim hugging the exact SDF contour (masked on top edge in Notch mode)
    if (uGlow.w > 0.001)
    {
        float rimGlow = exp(-pow(depthIn / 2.2, 2.0)) * 0.85 * uGlow.w * notchTopGlowMask;
        float innerBounce = exp(-depthIn / 10.0) * 0.16 * uGlow.w * notchTopGlowMask;
        col = saturate(col + uGlow.rgb * (rimGlow + innerBounce));
    }

    // Traveling Border Beam specular highlight (ported from libraries.dev BorderBeam)
    if (uPass.y > 0.005)
    {
        float3 bp = borderPathCoord(pCss, uShape.xy, min(uShape.z, min(uShape.x, uShape.y)));
        float sFrac = (uWall.z > 0.5) ? frac(atan2(pCss.x, -pCss.y) / 6.2831853) : frac(bp.x / bp.z);
        float d1 = abs(frac(sFrac - uPass.x + 0.5) - 0.5);
        float d2 = abs(frac(sFrac - uPass.x) - 0.5);
        float beamA = exp(-pow(d1 / 0.085, 2.0));
        float beamB = exp(-pow(d2 / 0.065, 2.0)) * 0.42;
        float rimMask = exp(-pow(depthIn / 2.6, 2.0)) * notchTopRimMask;
        float scatter = exp(-depthIn / 12.0) * 0.12 * notchTopRimMask;
        float3 beamCol = lerp(float3(1.0, 0.98, 0.95), max(uGlow.rgb, float3(0.95, 0.72, 0.72)), 0.45);
        col = saturate(col + beamCol * ((beamA + beamB) * (0.48 * rimMask + scatter) * uPass.y));
    }

    // Premultiplied alpha composite with outer drop shadow + colored silhouette halo
    float a = inside * uSub.w;
    float3 premul = col * a + uGlow.rgb * outerGlowA * (1.0 - a);
    float outAlpha = saturate(a + max(shadowAlpha, outerGlowA) * (1.0 - a));
    return float4(premul, outAlpha);
}
