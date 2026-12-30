// Optional regeneration only. Run with sharp installed and the path to lucide-static@1.91.0.
// Rust consumes the checked-in single-channel masks. No Node or SVG parsing at runtime.
const fs = require('node:fs');
const path = require('node:path');
const sharp = require('sharp');
const source = process.argv[2];
const names = `Keys keyboard
Mouse mouse-pointer-click
Gauge gauge
Pin map-pin
Signal signal
Clock clock-3
Run chevrons-right
Cross crosshair
Zoom zoom-in
Sun sun
Eye eye
EyeOff eye-off
Shield shirt
Potion flask-round
Board list-ordered
Sword swords
Gear settings
Lock lock-keyhole
Reset rotate-ccw
Grid layout-grid
Layout panels-top-left
User user-round
Keyboard keyboard-music
Search search
Close x
Back arrow-left
Magnet magnet
Plus plus
Star star
StarFilled star-filled
ItemPhysics box
OldAnimations sword
BlockHighlight focus
DamageTint heart-pulse
HurtCam scan-eye
GlintCustomizer sparkles
LowFire flame
FovChanger scan-line
Particles orbit
TimeChanger clock-fading
WeatherChanger cloud-snow
ChatTweaks messages-square
ConfirmDisconnect log-out
ScrollableTooltips mouse
Exclusive maximize
SkinLayers layers
InventoryHud backpack
PlayerPreview contact
GuiBlur blend
MotionBlur wind
Skybox mountain
Viewmodel hand
ColorCorrection palette
Hotbar gallery-horizontal
CameraTweaks move-3d
Nametags tags
ItemCounter layers-3
WavyCapes wind
LookBack rotate-ccw
NowPlaying music
TabList table-properties
Picture image
CustomText type
Enabled circle-check-big`.split('\n').map(line => line.split(' '));

// Muted surfaces and secondary strokes are baked into the coverage channel,
// so the outline and detail take the same tint without a second texture or draw.
const fill = {
  Keys: 0.16, Mouse: 0.45, Gauge: 0.14, Pin: 0.22, Clock: 0.15,
  Zoom: 0.2, Sun: 0.65, Eye: 0.16, Shield: 0.38, Potion: 0.27, Sword: 0.22,
  ItemPhysics: 0.23, OldAnimations: 0.22, DamageTint: 0.25, GlintCustomizer: 0.4,
  LowFire: 0.3, TimeChanger: 0.15, WeatherChanger: 0.18, ChatTweaks: 0.2,
  ScrollableTooltips: 0.15, Screenshots: 0.2, InventoryHud: 0.18, PlayerPreview: 0.18,
  GuiBlur: 0.3, Skybox: 0.23, Viewmodel: 0.22, ColorCorrection: 0.16, Nametags: 0.26,
};
const details = {
  Keys: [8], Mouse: [0,1,2,3], Gauge: [1], Pin: [0], Clock: [0], Run: [0],
  Cross: [0], Zoom: [1], Sun: [1,2,3,4,5,6,7,8], Eye: [0], Potion: [0],
  ItemPhysics: [1,2], BlockHighlight: [0,1,2,3], DamageTint: [0], HurtCam: [0,1,2,3],
  FovChanger: [0,1,2,3], Particles: [0], MotionBlur: [1], ItemCounter: [0,1],
};
function duotone(svg, key) {
  let index = 0;
  return svg.replace(/<(path|circle|rect|line|polyline|polygon)\b/g, tag => {
    const i = index++;
    const opacity = key === 'Signal' ? 0.4 + i * 0.15 : details[key]?.includes(i) ? 0.57 : 1;
    return tag + ' stroke-opacity="' + opacity + '"';
  });
}

// Valk-specific silhouettes on the same 24-unit grid as the shared controls.
const artwork = {
  SkinLayers: '<path fill="white" fill-opacity=".12" d="M5 5.5 12 2l7 3.5v8L12 17l-7-3.5Z"/><path d="m5 5.5 7 3.6 7-3.6M12 9v8"/><path opacity=".60" d="M2.5 14.5V17l9.5 5 9.5-5v-2.5"/>',
  LookBack: '<path d="M3 9a9.5 9.5 0 0 1 17 2.8M3 4v5h5"/><path fill="white" fill-opacity=".12" d="M5 16q7-10 14 0-7 10-14 0Z"/><circle cx="12" cy="16" r="2" fill="white"/>',
  NowPlaying: '<path d="M9 17V5l12-2v12M9 9l12-2"/><ellipse cx="6" cy="18" rx="3" ry="2.5" fill="white" fill-opacity=".42"/><ellipse cx="18" cy="16" rx="3" ry="2.5" fill="white" fill-opacity=".42"/>',
  WavyCapes: '<path fill="white" fill-opacity=".12" d="M6 3.5q6 2 12 0l1 7q.5 5.2 3 8-4 3-10 .7-5-1.6-10 .5 3.5-5 4-16.2Z"/><path opacity=".58" d="M9 8q-.3 4-1.5 7m7-7q0 3 1 5"/>',
  Gauge: '<path opacity=".52" d="M3 17a10 10 0 1 1 18 0"/><path d="M5 10l1 .5M12 5.5V7m7 3-1 .5M12 15l4-6"/><circle cx="12" cy="15" r="1.45" fill="white"/><path opacity=".6" d="M7 20h10"/>',
  Cross: '<path d="M4 9a9 9 0 0 1 5-5m6 0a9 9 0 0 1 5 5m0 6a9 9 0 0 1-5 5M9 20a9 9 0 0 1-5-5"/><path opacity=".65" d="M12 2v5m0 10v5M2 12h5m10 0h5"/><circle cx="12" cy="12" r="1.2" fill="white" stroke="none"/>',
  Eye: '<path opacity=".7" d="M2 11Q12 0 22 11Q12 22 2 11Z"/><circle cx="12" cy="11" r="3.3" fill="white" fill-opacity=".26"/><path d="M5 18q7 5 14 0m-3 0h3v3"/>',
  Shield: '<path fill="white" fill-opacity=".22" d="M3 4h5v3h8V4h5v8h-3v8H6v-8H3Z"/><path opacity=".68" d="m8 7 4 5 4-5M9 17h6"/>',
  Run: '<path opacity=".48" d="M2 8h5m-6 4h9m-8 4h5"/><path d="m10 6 6 6-6 6m6-12 6 6-6 6"/>',
  BlockHighlight: '<path d="m12 2 9 5v10l-9 5-9-5V7Z"/><path fill="white" fill-opacity=".27" stroke-opacity=".65" d="m3 7 9 5 9-5-9-5Z"/><path d="M12 12v10"/><path stroke-width="1.15" opacity=".65" stroke-dasharray="1 2.3" d="m3 17 9-5 9 5M12 12V2"/>',
  MotionBlur: '<path opacity=".5" d="M4 7h3m-6 5h5m-3 5h2"/><path fill="white" fill-opacity=".16" d="m12 5 9 2-3 13-9-2Z"/><path d="m14 9 3 .7"/>',
  GuiBlur: '<rect x="3" y="4" width="13" height="12" rx="3" opacity=".52"/><rect x="8" y="8" width="13" height="12" rx="3" fill="white" fill-opacity=".18"/><path d="M13 14h3m-1.5-1.5v3"/>',
};

// The large glyphs need open counters and distinct silhouettes. Use
// simplified details below 24px instead of shrinking the desktop drawing.
function opticalDrawing(key, size) {
  const small = size <= 24;
  const marks = {
    User: '<circle cx="12" cy="7" r="4"/><path d="M3.5 21v-1.6c0-3.1 3.2-5.3 8.5-5.3s8.5 2.2 8.5 5.3V21Z" fill="white" fill-opacity=".12"/>',
    Layout: '<rect x="2.5" y="3" width="19" height="18" rx="3"/><path d="M3 9h18M10 9v12"/>',
    Keyboard: '<rect x="2" y="5" width="20" height="14" rx="3"/><path d="M6 9h.1M10 9h.1M14 9h.1M18 9h.1M7 14.5h10"/>',
    Reset: '<path d="M4 10a8.3 8.3 0 1 1 1.4 7M4 4.5V10h5.5"/>',
    EyeOff: '<path d="m3 3 18 18M9 5.9c5-1.6 9.5.8 13 6.1l-2.7 3.4M6.3 7.4A22 22 0 0 0 2 12q6 9.4 14.5 5.3M10 10a2.9 2.9 0 0 0 4 4"/>',
    Grid: '<rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/>',
    Keys: '<rect x="2" y="5" width="20" height="14" rx="3"/>' +
      (small ? '<path d="M6 10h.2M10 10h.2M14 10h.2M18 10h.2M8 15h8"/>' :
       '<path stroke-width="1.85" d="M6 9h.15M10 9h.15M14 9h.15M18 9h.15M6 12.25h.15M10 12.25h.15M14 12.25h.15M18 12.25h.15"/><path d="M8 15.6h8"/>'),
    Mouse: '<path d="M9 8.5 21.5 13l-5.3 2.2-2.7 6.3Z" fill="white" fill-opacity=".12"/><path d="M4.6 4.3 6 5.7M2 9l2 .3M9 2l.3 2.1M4 14l1.5-1.6M14.4 4.1l-1.5 1.5"/>',
    PlayerPreview: '<rect x="4" y="3" width="16" height="18" rx="3"/><path d="M8 2v3M16 2v3"/><circle cx="12" cy="10" r="2.6"/><path d="M7.5 18v-.6A2.4 2.4 0 0 1 10 15h4a2.4 2.4 0 0 1 2.5 2.4v.6"/>',
    Gauge: '<path d="M3.3 17.5a10 10 0 1 1 17.4 0M6 20h12M12 14l5-6"/><circle cx="12" cy="14" r="1.4" fill="white"/>' +
      (small?'':'<path d="M5 13h1.2M7 8.5l.8.8M12 6v1.3M17.8 13H19"/>'),
    Signal: '<path stroke-width="2.4" d="M4 20v-3M9.3 20v-8M14.7 20V7M20 20V2"/>',
    Pin: '<path d="M20 10c0 5.4-8 12-8 12S4 15.4 4 10a8 8 0 1 1 16 0Z"/><circle cx="12" cy="10" r="3" fill="white" fill-opacity=".18"/>',
    Clock: '<circle cx="12" cy="12" r="9.5"/><path d="M12 6.5V12l4.3 2.4"/>',
    Cross: '<circle cx="12" cy="12" r="8"/><path d="M12 1.5v5M12 17.5v5M1.5 12h5M17.5 12h5"/><circle cx="12" cy="12" r="1.25" fill="white" stroke="none"/>',
    Run: '<path d="m8 5 7 7-7 7M15 5l7 7-7 7"/><path opacity=".72" d="M2 8h4M1 12h7M2 16h4"/>',
    Zoom: '<circle cx="10.5" cy="10.5" r="8"/><path d="M7 10.5h7M10.5 7v7M16.5 16.5l5 5"/>',
    Eye: '<path d="M1.8 11Q12-2 22.2 11Q12 24 1.8 11Z"/><circle cx="12" cy="11" r="3.1"/><path d="M6 19q6 4.5 13-.5m-3-.2h3.5v3"/>',
    Shield: '<path d="M3 4h6a3 3 0 0 0 6 0h6v9h-3v7H6v-7H3Z" fill="white" fill-opacity=".12"/><path d="m7.5 10 4.5 4 4.5-4"/>',
    Search: '<circle cx="10.4" cy="10.4" r="7.6"/><path d="m16.1 16.1 5 5"/>',
    ItemPhysics: '<path d="m12 2 9 5v10l-9 5-9-5V7Z"/><path d="m3 7 9 5 9-5M12 12v10"/><path stroke="none" fill="white" fill-opacity=".19" d="m12 2 9 5-9 5-9-5Z"/>',
    Board: '<path d="M8 5h13M8 12h10M8 19h8"/><path stroke-width="2.8" d="M3 5h.1M3 12h.1M3 19h.1"/>',
    Sun: '<circle cx="12" cy="12" r="5" fill="white" fill-opacity=".18"/><path d="M12 1.6v2.2M12 20.2v2.2M1.6 12h2.2M20.2 12h2.2M4.6 4.6l1.6 1.6M17.8 17.8l1.6 1.6M4.6 19.4l1.6-1.6M17.8 6.2l1.6-1.6"/>',
  };
  return marks[key] || artwork[key];
}

async function bake() {
  const sizes = [12,14,16,18,20,22,24,28,32,36,40,44,48,52,56,60,64];
  const tiles = [];
  for (const size of sizes) {
    for (const [key, name] of names) {
      const file = path.join(source, 'icons', (name === 'star-filled' ? 'star' : name) + '.svg');
      const stroke = size < 20 ? 2 : size <= 28 ? 1.85 : 1.65;
      const custom = opticalDrawing(key,size);
      const svg = custom
        ? `<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="${stroke}" stroke-linecap="round" stroke-linejoin="round">${custom}</svg>`
        : duotone(fs.readFileSync(file, 'utf8').replace('stroke="currentColor"', 'stroke="white"')
          .replace('stroke-width="2"',`stroke-width="${stroke}"`)
          .replace('fill="none"', name==='star-filled'?'fill="white"':fill[key]?`fill="white" fill-opacity="${fill[key]*0.55}"`:'fill="none"'),key);
      // Rasterize directly at the intended size so a second filter never
      // softens a stationary edge. Leave fractional coverage for diagonals.
      const mask = await sharp(Buffer.from(svg), {density: size * 3})
        .ensureAlpha().extractChannel(3).raw().toBuffer();
      if (mask.length !== size*size || !mask.some(a => a)) throw Error(file);
      for (let i=0;i<mask.length;i++) {
        const a = mask[i]/255;
        mask[i]=Math.round(255*Math.max(0,Math.min(1,a+0.52*a*(1-a)*(2*a-1))));
      }
      tiles.push(mask);
    }
  }
  fs.writeFileSync(path.join(__dirname,'lucide.a8'),Buffer.concat(tiles.splice(-names.length)));
  fs.writeFileSync(path.join(__dirname,'lucide-sizes.a8'),Buffer.concat(tiles));
  fs.copyFileSync(path.join(source, 'LICENSE'), path.join(__dirname, 'Lucide-LICENSE.txt'));
  const rust = '// Generated by assets/bake-icons.cjs in lucide.a8 tile order.\n' +
    '#[derive(Clone, Copy)]\n#[repr(u8)]\npub(crate) enum Symbol {\n' +
    names.map(([key]) => '    '+key+',').join('\n') + '\n}\n';
  fs.writeFileSync(path.join(__dirname,'../src/modern_font/symbol.rs'), rust);
}
bake().catch(error => { console.error(error); process.exitCode = 1; });
