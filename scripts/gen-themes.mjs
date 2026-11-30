#!/usr/bin/env node
// Genera crates/mk_theme/src/tokens.rs a partir del motion-kit web (la fuente de verdad del diseño).
//
// Lee, sin dependencias:
//   <web>/packages/motion-kit/src/css/tokens.css      espaciado, radios, escala tipográfica, curvas, duraciones, sombras
//   <web>/packages/motion-kit/src/css/themes/*.css    las 19 paletas Material 3 (37 roles, modo claro y oscuro)
//   <web>/packages/motion-kit/src/css/default-theme.css   para saber qué paleta es la de por defecto
//   <web>/packages/motion-kit/src/theme/presets.ts    nombre, semilla y visibilidad de cada paleta
//   <web>/packages/motion-kit/src/core/timing.ts      resortes (TIMING.springs)
//   <web>/packages/motion-kit/src/core/gsap.ts        curvas GSAP que no tienen variable CSS
//
// Uso (desde la raíz de motion-kit-gpui):
//   node scripts/gen-themes.mjs [--web <ruta al repo motion-kit>] [--check]
// Por defecto el repo web se busca en ../../motion-kit (al lado de la carpeta Terminal) o en $MK_WEB_KIT.
// --check no escribe: sale con código 1 si el archivo generado no coincide (útil en CI local).
// Después de generar, `cargo fmt -p mk_theme` deja el archivo con el formato del repo (el script ya
// lo intenta; si cargo no está en el PATH, avisa).

import { readFileSync, writeFileSync, readdirSync, existsSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, '..');
const args = process.argv.slice(2);
const check = args.includes('--check');
const webArg = args.indexOf('--web');
const web = resolve(
  webArg >= 0 ? args[webArg + 1] : process.env.MK_WEB_KIT ?? join(root, '..', '..', 'motion-kit'),
);
const pkg = join(web, 'packages', 'motion-kit');
const css = join(pkg, 'src', 'css');
if (!existsSync(join(css, 'tokens.css'))) {
  console.error(`No encuentro ${join(css, 'tokens.css')}. Pasa --web <ruta al repo motion-kit> o define MK_WEB_KIT.`);
  process.exit(2);
}
const out = join(root, 'crates', 'mk_theme', 'src', 'tokens.rs');
const read = (p) => readFileSync(p, 'utf8').replace(/\r\n/g, '\n');
const version = JSON.parse(read(join(pkg, 'package.json'))).version;

// ---------- utilidades ----------
const snake = (s) => s.replace(/-/g, '_');
const upper = (s) => snake(s).toUpperCase();
const camel = (s) => s.replace(/(^|-)([a-z0-9])/g, (_, __, c) => c.toUpperCase());
const f32 = (n) => {
  const s = String(Number(n));
  return s.includes('.') || s.includes('e') ? s : `${s}.0`;
};
const hex = (h) => `0x${h.slice(1).toUpperCase()}`;
const fail = (msg) => {
  console.error(msg);
  process.exit(2);
};

// ---------- tokens.css ----------
const tokensCss = read(join(css, 'tokens.css'));
const vars = new Map();
for (const m of tokensCss.matchAll(/(--[a-z0-9-]+)\s*:\s*([^;]+);/g)) if (!vars.has(m[1])) vars.set(m[1], m[2].trim());
const px = (v, name) => {
  if (/^-?[\d.]+px$/.test(v)) return parseFloat(v);
  if (/^[\d.]+rem$/.test(v)) return parseFloat(v) * 16;
  const ref = v.match(/^var\((--[a-z0-9-]+)\)$/);
  if (ref) return px(vars.get(ref[1]), ref[1]);
  return fail(`${name}: valor en px no reconocido: ${v}`);
};

const spaces = [...vars].filter(([k]) => /^--mk-space-\d+$/.test(k)).map(([k, v]) => [k.slice(11), px(v, k)]);
const breakpoint = px(vars.get('--mk-breakpoint'), '--mk-breakpoint');
const radii = [...vars].filter(([k]) => k.startsWith('--mk-radius-')).map(([k, v]) => [k.slice(12), px(v, k)]);

const typeRoles = [];
for (const role of ['display', 'headline', 'title', 'body', 'label'])
  for (const size of ['large', 'medium', 'small']) {
    const g = (p) => vars.get(`--md-sys-typescale-${role}-${size}-${p}`) ?? fail(`falta typescale ${role}-${size}-${p}`);
    typeRoles.push({
      name: `${role}_${size}`,
      size: px(g('size')),
      line: px(g('line-height')),
      weight: Number(g('weight')),
      tracking: px(g('tracking')),
    });
  }

// linear(): resuelve posiciones como CSS Easing Level 2 (huecos repartidos a partes iguales).
function linearPoints(body, name) {
  const entries = [];
  for (const part of body.split(',')) {
    const tokens = part.trim().split(/\s+/);
    const y = Number(tokens[0]);
    if (!Number.isFinite(y)) fail(`${name}: punto no numérico ${part}`);
    const xs = tokens.slice(1).map((t) => parseFloat(t) / 100);
    if (xs.length === 0) entries.push({ y, x: null });
    for (const x of xs) entries.push({ y, x });
  }
  if (entries[0].x === null) entries[0].x = 0;
  if (entries.at(-1).x === null) entries.at(-1).x = 1;
  let max = 0;
  for (const e of entries) if (e.x !== null) e.x = max = Math.max(e.x, max);
  for (let i = 0; i < entries.length; i++) {
    if (entries[i].x !== null) continue;
    let j = i;
    while (entries[j].x === null) j++;
    const a = entries[i - 1].x;
    const b = entries[j].x;
    for (let k = i; k < j; k++) entries[k].x = a + ((b - a) * (k - i + 1)) / (j - i + 1);
    i = j;
  }
  return entries.map((e) => [Number(e.x.toFixed(6)), e.y]);
}

const eases = [];
for (const [k, v] of vars) {
  if (!k.startsWith('--mk-ease-')) continue;
  const name = k.slice(10);
  let m;
  if ((m = v.match(/^cubic-bezier\(([^)]+)\)$/))) {
    const p = m[1].split(',').map(Number);
    if (p.length !== 4 || p.some((n) => !Number.isFinite(n))) fail(`${k}: cubic-bezier inválida`);
    eases.push({ name, css: k, kind: 'cubic', p });
  } else if ((m = v.match(/^linear\((.+)\)$/))) {
    eases.push({ name, css: k, kind: 'linear', points: linearPoints(m[1], k) });
  } else if ((m = v.match(/^var\((--mk-ease-[a-z0-9-]+)\)$/))) {
    eases.push({ name, css: k, kind: 'alias', of: m[1].slice(10) });
  } else fail(`${k}: curva no reconocida ${v}`);
}

const durs = [...vars].filter(([k]) => k.startsWith('--mk-dur')).map(([k, v]) => {
  const ms = v.endsWith('ms') ? parseFloat(v) : parseFloat(v) * 1000;
  return [k === '--mk-dur' ? 'BASE' : upper(k.slice(9)), Math.round(ms), k];
});

const shadows = [];
for (const name of ['--mk-shadow', '--mk-shadow-soft']) {
  const v = vars.get(name) ?? fail(`falta ${name}`);
  const layers = [...v.matchAll(/(-?[\d.]+)(?:px)?\s+(-?[\d.]+)px\s+([\d.]+)px\s+rgb\(0 0 0 \/ ([\d.]+)\)/g)].map((m) =>
    m.slice(1, 5).map(Number),
  );
  if (layers.length === 0) fail(`${name}: sin capas`);
  shadows.push([name === '--mk-shadow' ? 'SHADOW' : 'SHADOW_SOFT', layers, name]);
}

// ---------- curvas GSAP sin variable CSS ----------
const gsapTs = read(join(pkg, 'src', 'core', 'gsap.ts'));
const curvesBlock = gsapTs.match(/const CURVES[^{]*\{([\s\S]*?)\n\};/)?.[1] ?? fail('gsap.ts: no encuentro CURVES');
const cssEaseNames = new Set(eases.map((e) => snake(e.name)));
const gsapCurves = [];
for (const m of curvesBlock.matchAll(/^\s*(\w+):\s*(.+?),?$/gm)) {
  const key = m[1].replace(/[A-Z]/g, (c) => `_${c.toLowerCase()}`);
  const val = m[2].trim().replace(/,$/, '');
  let c;
  if ((c = val.match(/^'([-\d.]+),([-\d.]+),([-\d.]+),([-\d.]+)'$/))) {
    if (!cssEaseNames.has(key)) gsapCurves.push({ name: key, kind: 'cubic', p: c.slice(1, 5).map(Number) });
  } else if ((c = val.match(/^springPath\(([\d.]+)\)$/))) {
    gsapCurves.push({ name: key, kind: 'ratio', ratio: Number(c[1]) });
  }
}

// ---------- resortes ----------
const timingTs = read(join(pkg, 'src', 'core', 'timing.ts'));
const springsBlock = timingTs.match(/springs:\s*Object\.freeze\(\{([\s\S]*?)\}\)/)?.[1] ?? fail('timing.ts: sin springs');
const springs = [...springsBlock.matchAll(/(\w+):\s*\[(\d+(?:\.\d+)?),\s*(\d+(?:\.\d+)?)\]/g)].map((m) => [
  m[1].replace(/[A-Z]/g, (c) => `_${c}`).toUpperCase(),
  Number(m[2]),
  Number(m[3]),
]);

// ---------- paletas ----------
const presetsTs = read(join(pkg, 'src', 'theme', 'presets.ts'));
const presets = [
  ...presetsTs.matchAll(/\{\s*id:\s*'([^']+)',\s*name:\s*'([^']+)',\s*hidden:\s*(true|false),[^}]*?seed:\s*'(#[0-9a-fA-F]{6})'\s*\}/g),
].map((m) => ({ id: m[1], name: m[2], hidden: m[3] === 'true', seed: m[4] }));
const blocks = (s) =>
  [...s.matchAll(/\{([^{}]*)\}/g)]
    .map((m) => [...m[1].matchAll(/--md-sys-color-([a-z-]+):\s*(#[0-9a-fA-F]{6})/g)].map((x) => [x[1], x[2].toLowerCase()]))
    .filter((b) => b.length > 0);
const themeFiles = readdirSync(join(css, 'themes')).filter((f) => f.endsWith('.css'));
const palettes = [];
let roleNames = null;
for (const p of presets) {
  const file = `${p.id}.css`;
  if (!themeFiles.includes(file)) fail(`presets.ts nombra ${p.id} pero no existe themes/${file}`);
  const b = blocks(read(join(css, 'themes', file)));
  if (b.length < 2) fail(`${file}: esperaba un bloque claro y uno oscuro`);
  const [light, dark] = b;
  const names = light.map(([k]) => k);
  if (names.length !== 37) fail(`${file}: ${names.length} roles (esperaba 37)`);
  if (JSON.stringify(names) !== JSON.stringify(dark.map(([k]) => k))) fail(`${file}: claro y oscuro con roles distintos`);
  roleNames ??= names;
  if (JSON.stringify(names) !== JSON.stringify(roleNames)) fail(`${file}: orden de roles distinto`);
  palettes.push({ ...p, light, dark });
}
for (const f of themeFiles) if (!presets.some((p) => `${p.id}.css` === f)) fail(`themes/${f} no está en presets.ts`);
const def = blocks(read(join(css, 'default-theme.css')));
const defaultPalette = palettes.find((p) => JSON.stringify(p.light) === JSON.stringify(def[0]) && JSON.stringify(p.dark) === JSON.stringify(def[1]));
if (!defaultPalette) fail('default-theme.css no coincide con ninguna paleta');

// ---------- emisión ----------
const L = [];
const w = (s = '') => L.push(s);
w(`// @generated por scripts/gen-themes.mjs desde @yewdiel21/motion-kit ${version} (tokens.css, themes/*.css,`);
w('// theme/presets.ts, core/timing.ts, core/gsap.ts). No editar a mano: vuelve a ejecutar el script.');
w('//! Tokens del motion-kit web, tal cual: espaciado, radios, escala tipográfica Material 3, curvas,');
w('//! duraciones, resortes, sombras y las 19 paletas (37 roles Material 3, claro y oscuro).');
w('//!');
w('//! Los tipos que usan viven en [`crate::motion`] y [`crate::palette`]; la correspondencia con los nombres');
w('//! de `mk_theme` está en `docs/teoria-de-diseno.md`.');
w('#![allow(clippy::excessive_precision, clippy::unreadable_literal)]');
w();
w(`/// Versión del paquete web del que salieron estos valores.`);
w(`pub const WEB_KIT_VERSION: &str = "${version}";`);
w();
w('/// `--mk-space-*` (px). Pasos de 4 px.');
w('pub mod space {');
for (const [n, v] of spaces) w(`    /// \`--mk-space-${n}\``), w(`    pub const S${n}: f32 = ${f32(v)};`);
w(`    /// \`--mk-breakpoint\`: ancho por debajo del cual la navegación pasa a móvil.`);
w(`    pub const BREAKPOINT: f32 = ${f32(breakpoint)};`);
w('}');
w();
w('/// `--mk-radius-*` (px; `card` venía en rem).');
w('pub mod radius {');
for (const [n, v] of radii) w(`    /// \`--mk-radius-${n}\``), w(`    pub const ${upper(n.replace(/^(\d)/, 'R$1'))}: f32 = ${f32(v)};`);
w('}');
w();
w('/// Escala tipográfica Material 3 (`--md-sys-typescale-*`): tamaño, interlineado y tracking en px.');
w('pub mod type_scale {');
w('    use crate::TypeStyle;');
for (const t of typeRoles)
  w(`    /// \`.mk-type-${t.name.replace('_', '-')}\``),
    w(
      `    pub const ${upper(t.name)}: TypeStyle = TypeStyle { size: ${f32(t.size)}, line_height: ${f32(t.line)}, weight: ${f32(t.weight)}, tracking: ${f32(t.tracking)} };`,
    );
w(`    /// Los 15 estilos en orden (display, headline, title, body, label × large, medium, small).`);
w(`    pub const ALL: [(&str, TypeStyle); ${typeRoles.length}] = [`);
for (const t of typeRoles) w(`        ("${t.name.replace('_', '-')}", ${upper(t.name)}),`);
w('    ];');
w('}');
w();
w('/// `--mk-dur*`.');
w('pub mod duration {');
w('    use std::time::Duration;');
for (const [n, ms, k] of durs) w(`    /// \`${k}\``), w(`    pub const ${n}: Duration = Duration::from_millis(${ms});`);
w('}');
w();
w('/// Curvas `--mk-ease-*` (y las de `EASE` de GSAP que no tienen variable CSS).');
w('pub mod ease {');
w('    use crate::motion::{CubicBezier, Ease, LinearEase};');
for (const e of eases) {
  w(`    /// \`${e.css}\``);
  if (e.kind === 'cubic') w(`    pub const ${upper(e.name)}: Ease = Ease::Cubic(CubicBezier::new(${e.p.map(f32).join(', ')}));`);
  else if (e.kind === 'alias') w(`    pub const ${upper(e.name)}: Ease = ${upper(e.of)};`);
  else
    w(
      `    pub const ${upper(e.name)}: Ease = Ease::Linear(LinearEase::new(&[${e.points.map(([x, y]) => `(${f32(x)}, ${f32(y)})`).join(', ')}]));`,
    );
}
for (const g of gsapCurves) {
  w(`    /// \`EASE.${g.name.replace(/_([a-z])/g, (_, c) => c.toUpperCase())}\` (GSAP, sin variable CSS)`);
  if (g.kind === 'cubic') w(`    pub const ${upper(g.name)}: Ease = Ease::Cubic(CubicBezier::new(${g.p.map(f32).join(', ')}));`);
  else w(`    pub const ${upper(g.name)}: Ease = Ease::Ratio(${f32(g.ratio)});`);
}
const allEases = [...eases.map((e) => e.name), ...gsapCurves.map((g) => g.name)].map(snake);
w(`    /// Todas, con su nombre (para la galería y los tests).`);
w(`    pub const ALL: [(&str, Ease); ${allEases.length}] = [`);
for (const n of allEases) w(`        ("${n}", ${upper(n)}),`);
w('    ];');
w('}');
w();
w('/// `TIMING.springs`: resortes físicos `[stiffness, damping]` (masa 1), como los de Motion/Framer.');
w('pub mod spring {');
w('    use crate::motion::Spring;');
for (const [n, k, c] of springs) w(`    pub const ${n}: Spring = Spring::new(${f32(k)}, ${f32(c)});`);
w(`    pub const ALL: [(&str, Spring); ${springs.length}] = [`);
for (const [n] of springs) w(`        ("${n.toLowerCase()}", ${n}),`);
w('    ];');
w('}');
w();
w('/// `--mk-shadow` y `--mk-shadow-soft`: capas `(x, y, blur, alfa del negro)`.');
w('pub mod shadow {');
for (const [n, layers, k] of shadows)
  w(`    /// \`${k}\``), w(`    pub const ${n}: [(f32, f32, f32, f32); ${layers.length}] = [${layers.map((l) => `(${l.map(f32).join(', ')})`).join(', ')}];`);
w('}');
w();
w('/// Las 19 paletas del kit web, en el orden de `theme/presets.ts`.');
w('pub mod palettes {');
w('    use super::{M3Roles, PaletteId};');
w('    use crate::palette::Palette;');
w();
const roles = (list) => list.map(([k, v]) => `${snake(k)}: ${hex(v)}`).join(', ');
for (const p of palettes) {
  w(`    /// \`data-mk-theme="${p.id}"\` (${p.name}, semilla \`${p.seed}\`${p.hidden ? ', oculta en el selector por defecto' : ''}).`);
  w(`    pub const ${upper(p.id)}: Palette = Palette {`);
  w(`        id: PaletteId::${camel(p.id)},`);
  w(`        slug: "${p.id}",`);
  w(`        name: "${p.name}",`);
  w(`        seed: ${hex(p.seed)},`);
  w(`        hidden: ${p.hidden},`);
  w(`        light: M3Roles { ${roles(p.light)} },`);
  w(`        dark: M3Roles { ${roles(p.dark)} },`);
  w('    };');
}
w();
w(`    pub const ALL: [Palette; ${palettes.length}] = [${palettes.map((p) => upper(p.id)).join(', ')}];`);
w(`    /// La paleta de \`default-theme.css\` (la que pinta el kit web sin \`data-mk-theme\`).`);
w(`    pub const DEFAULT: PaletteId = PaletteId::${camel(defaultPalette.id)};`);
w('}');
w();
w('/// Identificador de cada paleta (mismo orden que [`palettes::ALL`]).');
w('#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]');
w('pub enum PaletteId {');
for (const p of palettes) w(`    /// \`${p.id}\``), w(`    ${camel(p.id)},`);
w('}');
w();
w('impl PaletteId {');
w(`    pub const ALL: [PaletteId; ${palettes.length}] = [${palettes.map((p) => `PaletteId::${camel(p.id)}`).join(', ')}];`);
w();
w('    /// La paleta con sus roles.');
w("    pub const fn palette(self) -> &'static crate::palette::Palette {");
w('        &palettes::ALL[self as usize]');
w('    }');
w('}');
w();
w(`/// Los 37 roles Material 3 (\`--md-sys-color-<rol>\`) de un modo, como \`0xRRGGBB\`.`);
w('#[derive(Clone, Copy, Debug, PartialEq, Eq)]');
w('pub struct M3Roles {');
for (const r of roleNames) w(`    /// \`--md-sys-color-${r}\``), w(`    pub ${snake(r)}: u32,`);
w('}');
w();
w('impl M3Roles {');
w(`    /// Los roles con su nombre CSS, en el orden de los archivos del kit.`);
w(`    pub const fn entries(&self) -> [(&'static str, u32); ${roleNames.length}] {`);
w(`        [${roleNames.map((r) => `("${r}", self.${snake(r)})`).join(', ')}]`);
w('    }');
w('}');
let text = L.join('\n') + '\n';
// El archivo pasa por rustfmt para que `cargo fmt --check` no lo marque.
function rustfmt(src) {
  try {
    return execFileSync('rustfmt', ['--edition', '2024', '--emit', 'stdout'], { input: src, encoding: 'utf8' });
  } catch (e) {
    console.warn(`rustfmt no disponible (${e.message.split('\n')[0]}); el archivo queda sin formatear.`);
    return src;
  }
}
text = rustfmt(text).replace(/\r\n/g, '\n');

if (check) {
  const current = existsSync(out) ? read(out) : '';
  if (current !== text) {
    console.error('crates/mk_theme/src/tokens.rs no está al día con el motion-kit web: ejecuta node scripts/gen-themes.mjs');
    process.exit(1);
  }
  console.log(`tokens.rs al día con motion-kit ${version}.`);
} else {
  writeFileSync(out, text);
  console.log(
    `tokens.rs: ${palettes.length} paletas × 2 modos, ${spaces.length} espacios, ${radii.length} radios, ${typeRoles.length} estilos de texto, ` +
      `${eases.length + gsapCurves.length} curvas, ${springs.length} resortes (motion-kit ${version}).`,
  );
}
