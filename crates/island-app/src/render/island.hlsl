// Shader island.
//  - ps_main    : bentuk berbasis SDF (signed distance field) — AA analitik + efek "gooey".
//  - ps_content : menumpuk tekstur konten (hasil Direct2D, di-cache) + bar visualizer.
//                 Bar digambar di sini tiap frame sehingga musik yang diputar tidak memaksa
//                 Direct2D menggambar ulang.

Texture2D content : register(t0);

cbuffer Island : register(b0)
{
    float4 pill;      // center.xy, halfSize.xy (px)
    float4 bubble;    // center.xy, radius, enabled (>0.5)
    float4 params;    // radius sudut, k gooey, alpha bayangan, sebaran bayangan (px)
    float4 extra;     // opacity keseluruhan, garis tepi kontras tinggi (px), -, -
    float4 bar_color; // rgb premultiplied, alpha
    float4 bar_info;  // jumlah bar, -, -, -
    float4 bars[5];   // x, y, w, h (px)
};

float4 vs_main(uint id : SV_VertexID) : SV_Position
{
    float2 uv = float2((id << 1) & 2, id & 2);
    return float4(uv * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0);
}

float sd_round_box(float2 p, float2 b, float r)
{
    float2 q = abs(p) - b + r;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}

float smin(float a, float b, float k)
{
    float h = saturate(0.5 + 0.5 * (b - a) / k);
    return lerp(b, a, h) - k * h * (1.0 - h);
}

float shape(float2 p)
{
    float d = sd_round_box(p - pill.xy, pill.zw, params.x);
    if (bubble.w > 0.5)
    {
        float dc = length(p - bubble.xy) - bubble.z;
        d = params.y > 0.001 ? smin(d, dc, params.y) : min(d, dc);
    }
    return d;
}

float4 ps_main(float4 pos : SV_Position) : SV_Target
{
    float2 p = pos.xy;
    float d = shape(p);

    // Anti-aliasing analitik: lebar transisi = 1 piksel layar.
    float aa = max(fwidth(d), 1e-4);
    float fill = saturate(0.5 - d / aa);

    // Bayangan lembut, sedikit turun ke bawah.
    float spread = max(params.w, 1.0);
    float ds = shape(p - float2(0.0, spread * 0.3));
    float s = saturate(1.0 - ds / spread);
    float shadow = params.z * s * s;

    float a = (fill + shadow * (1.0 - fill)) * extra.x;
    // Kontras tinggi: garis tepi putih selebar extra.y di sisi dalam bentuk.
    float ring = 0.0;
    if (extra.y > 0.0)
    {
        float w = extra.y;
        ring = saturate(0.5 - (abs(d + w * 0.5) - w * 0.5) / aa) * extra.x;
    }
    return float4(ring, ring, ring, max(a, ring)); // premultiplied
}

float4 ps_content(float4 pos : SV_Position) : SV_Target
{
    float4 c = content.Load(int3(pos.xy, 0));
    float coverage = 0.0;
    int n = (int)bar_info.x;
    [unroll] for (int i = 0; i < 5; i++)
    {
        float4 b = bars[i];
        float2 half_size = b.zw * 0.5;
        float d = sd_round_box(pos.xy - (b.xy + half_size), half_size, half_size.x);
        float cov = saturate(0.5 - d / max(fwidth(d), 1e-4));
        coverage = max(coverage, i < n ? cov : 0.0);
    }
    float a = coverage * bar_color.a;
    return c * (1.0 - a) + float4(bar_color.rgb * a, a);
}
