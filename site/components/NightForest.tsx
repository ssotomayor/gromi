import { seeded } from "@/lib/seeded";

const n = (v: number) => Math.round(v * 10) / 10;

type Hill = (x: number) => number;

const wave =
  (base: number, height: number, length: number, shift: number): Hill =>
  (x) =>
    base - height * Math.sin((x + shift) / length) - height * 0.4 * Math.sin((x + shift) / (length * 0.37));

const FAR = wave(122, 14, 210, 60);
const MID = wave(188, 12, 250, 420);
const NEAR = wave(256, 7, 300, 160);

function ground(hill: Hill) {
  let d = "M0 340";
  for (let x = 0; x <= 1440; x += 24) d += ` L${x} ${n(hill(x))}`;
  return `${d} V340 Z`;
}

type Pine = [x: number, height: number];
type Row = { hill: Hill; pines: Pine[]; fill: string; lit: string };

/* Trees stand on their hill's own curve, so none can float. The window hides the middle, so the sides carry the wood. */
const FAR_ROW: Row = {
  hill: FAR,
  fill: "#2B1B33",
  lit: "#35233E",
  pines: [
    [18, 66], [58, 88], [104, 72], [150, 98], [196, 78], [238, 90], [286, 68], [340, 84], [410, 62], [500, 76],
    [590, 58], [700, 72], [790, 60], [880, 78], [960, 64], [1040, 84], [1100, 70], [1150, 94], [1200, 74], [1246, 102],
    [1294, 80], [1338, 96], [1382, 72], [1424, 90],
  ],
};
const MID_ROW: Row = {
  hill: MID,
  fill: "#1B2A20",
  lit: "#263A2A",
  pines: [
    [6, 128], [168, 122], [212, 90], [262, 136], [318, 98], [400, 80], [520, 92], [660, 74], [820, 86], [950, 78],
    [1060, 96], [1128, 128], [1180, 94], [1232, 142], [1288, 106], [1356, 134], [1404, 100],
  ],
};

/** One side of a pine from its tip down: boughs that droop to a point, then tuck back in. */
function boughs(x: number, base: number, h: number, side: 1 | -1, r: () => number) {
  const tiers = Math.max(4, Math.round(h / 20));
  const skirt = base - h * 0.1;
  const step = (skirt - (base - h)) / (tiers + 0.4);
  let d = "";
  let y = base - h;
  let inner = 0;
  for (let i = 1; i <= tiers; i++) {
    const out = h * 0.27 * Math.pow(i / tiers, 0.85) * (0.9 + r() * 0.2);
    const bottom = base - h + step * (i + 0.4) + (r() - 0.5) * step * 0.2;
    d += ` Q${n(x + side * (inner + (out - inner) * 0.35))} ${n(y + (bottom - y) * 0.65)} ${n(x + side * out)} ${n(bottom)}`;
    inner = i === tiers ? 0 : out * 0.5;
    y = bottom - step * 0.16;
    d += ` Q${n(x + side * (out + inner) * 0.5)} ${n(bottom + step * 0.04)} ${n(x + side * inner)} ${n(y)}`;
  }
  return `M${x} ${n(base - h)}${d} Z`;
}

function row({ hill, pines, fill, lit }: Row, seed: number) {
  const r = seeded(seed);
  return (
    <g>
      {pines.map(([x, h]) => {
        const base = n(hill(x) + 3);
        return (
          <g key={x}>
            <rect x={n(x - h * 0.022)} y={n(base - h * 0.16)} width={n(h * 0.044)} height={n(h * 0.16 + 3)} fill={fill} />
            <path d={boughs(x, base, h, -1, r)} fill={fill} />
            <path d={boughs(x, base, h, 1, r)} fill={lit} />
          </g>
        );
      })}
      <path d={ground(hill)} fill={fill} />
    </g>
  );
}

const HOUSE_X = 84;

function grass() {
  const r = seeded(11);
  return Array.from({ length: 64 }, (_, i) => {
    const x = Math.round(i * 22.6 + r() * 14);
    if (Math.abs(x - HOUSE_X + 5) < 22) return null; // the doorway
    const y = n(NEAR(x) + 1.5);
    const h = 6 + r() * 6;
    const lean = (r() - 0.5) * 4;
    return (
      <path
        key={i}
        d={`M${x - 4} ${y} Q${x - 4} ${n(y - h * 0.5)} ${n(x - 6 + lean)} ${n(y - h * 0.8)} Q${x - 2} ${n(y - h * 0.4)} ${x - 1} ${y} Q${x} ${n(y - h * 0.6)} ${n(x + 1 + lean)} ${n(y - h)} Q${x + 2} ${n(y - h * 0.5)} ${x + 2} ${y} Q${x + 4} ${n(y - h * 0.4)} ${n(x + 7 + lean)} ${n(y - h * 0.7)} Q${x + 5} ${n(y - h * 0.3)} ${x + 5} ${y} Z`}
        fill={i % 3 ? "#22321F" : "#2C3F22"}
      />
    );
  });
}

/** A toadstool's cap, 100 wide with the middle of its rim at 0,0: gills, dome, the side away from the moon, spots. */
function Cap({ dome = "#C4174E", shade = "#8E0D38" }: { dome?: string; shade?: string }) {
  return (
    <>
      <ellipse cx={0} cy={3} rx={43} ry={8} fill="#B89A80" />
      <path d="M-30 3 L-9 9 M-18 0 L-5 9 M-6 -2 L-2 10 M6 -2 L2 10 M18 0 L5 9 M30 3 L9 9" stroke="#8F7461" strokeWidth={1.2} />
      <path d="M-50 1 C-53 -30 -30 -58 0 -58 C30 -58 53 -30 50 1 C50 8 44 9 39 6 Q0 -9 -39 6 C-44 9 -50 8 -50 1 Z" fill={dome} />
      <path d="M-50 1 C-53 -30 -30 -58 0 -58 C-20 -50 -36 -28 -31 3.5 L-39 6 C-44 9 -50 8 -50 1 Z" fill={shade} />
      <path d="M14 -51 Q36 -42 43 -18" stroke="#F2809A" strokeWidth={2.4} strokeLinecap="round" fill="none" opacity={0.7} />
      <g fill="#FFF2DD">
        <ellipse cx={3} cy={-40} rx={9} ry={7} />
        <ellipse cx={-21} cy={-25} rx={6.4} ry={7.4} transform="rotate(24 -21 -25)" />
        <ellipse cx={26} cy={-22} rx={7} ry={8} transform="rotate(-24 26 -22)" />
        <ellipse cx={4} cy={-14} rx={5} ry={4.2} />
        <ellipse cx={-40} cy={-8} rx={3.4} ry={5} transform="rotate(12 -40 -8)" opacity={0.8} />
        <ellipse cx={43} cy={-5} rx={2.8} ry={4.4} transform="rotate(-10 43 -5)" />
        <ellipse cx={-14} cy={-46} rx={3.4} ry={2.6} transform="rotate(-24 -14 -46)" />
      </g>
    </>
  );
}

const TOADSTOOLS: [x: number, scale: number, lean: number][] = [
  [176, 0.3, 6], [196, 0.2, -8], [548, 0.3, -5], [572, 0.19, 9], [884, 0.24, 5],
  [1296, 0.4, -5], [1330, 0.25, 8], [1392, 0.32, 4],
];

function toadstool([x, scale, lean]: (typeof TOADSTOOLS)[number]) {
  return (
    <g key={x} transform={`translate(${x} ${n(NEAR(x) + 2)}) rotate(${lean}) scale(${scale}) translate(0 -42)`}>
      <path d="M-10 2 C-9 18 -14 32 -16 42 Q0 50 16 42 C14 32 9 18 10 2 Z" fill="#E9D7BE" />
      <path d="M-10 2 C-9 18 -14 32 -16 42 Q-12 45 -7 45.5 C-6 32 -4 18 -4 2 Z" fill="#C6AC93" />
      <Cap />
    </g>
  );
}

/** Someone's home: the same toadstool grown up, with a door, a lit window and a stovepipe. */
function House() {
  return (
    <g transform={`translate(${HOUSE_X} ${n(NEAR(HOUSE_X) + 4)})`}>
      <ellipse cx={0} cy={0} rx={62} ry={7} fill="#0F160E" opacity={0.6} />
      <path className="smoke" d="M37 -138 q7 -10 1 -20 q-7 -11 1 -22 q6 -9 1 -18" stroke="#BBA8B8" strokeWidth={3.4} strokeLinecap="round" fill="none" opacity={0.3} />
      <path d="M32 -132 h10 v30 h-10 Z" fill="#4A3340" />
      <rect x={30} y={-136} width={14} height={5} rx={2} fill="#5E4351" />
      <path d="M-31 -72 C-30 -44 -38 -20 -42 -2 Q0 8 42 -2 C38 -20 30 -44 31 -72 Z" fill="#E9D7BE" />
      <path d="M-31 -72 C-30 -44 -38 -20 -42 -2 Q-34 1 -25 2 C-22 -22 -18 -46 -18 -72 Z" fill="#C6AC93" />
      <path d="M-31 -66 Q0 -52 31 -66 L31 -72 H-31 Z" fill="#8F7461" opacity={0.55} />
      <path d="M-19 3 V-25 a14 14 0 0 1 28 0 V3 Q-5 5 -19 3 Z" fill="#A98A70" />
      <path d="M-16 3 V-25 a11 11 0 0 1 22 0 V3 Q-5 4.6 -16 3 Z" fill="#6B3F2A" />
      <path d="M-9 3.6 V-34.6 M-1 3.8 V-34.6" stroke="#54301F" strokeWidth={1.2} />
      <circle cx={2} cy={-14} r={1.7} fill="#F2C14E" />
      <circle cx={21} cy={-41} r={30} fill="url(#lampglow)" />
      <circle cx={21} cy={-41} r={9.4} fill="#6B3F2A" />
      <circle className="lamp" cx={21} cy={-41} r={7.2} fill="#F2C14E" />
      <path d="M21 -49 V-33 M13 -41 H29" stroke="#6B3F2A" strokeWidth={1.6} />
      <path d="M-24 6 Q-5 0 14 6 Q-5 12 -24 6 Z" fill="#4B4550" />
      <g transform="translate(0 -70) scale(1.46 1.1)">
        <Cap />
      </g>
    </g>
  );
}

function stars() {
  const r = seeded(7);
  const sizes = [0.7, 0.9, 1.1, 1.4];
  return Array.from({ length: 90 }, (_, i) => {
    const twinkles = r() < 1 / 3;
    return (
      <circle
        key={i}
        className={twinkles ? "twinkle" : undefined}
        cx={Math.round(r() * 1440)}
        cy={Math.round(r() * 520)}
        r={sizes[Math.floor(r() * sizes.length)]}
        fill="#FFF2DD"
        opacity={n(0.25 + r() * 0.55)}
        style={twinkles ? { animationDelay: `${(r() * 5).toFixed(1)}s` } : undefined}
      />
    );
  });
}

/** The hero's night: sky and moon from the top, three hills of pines from the bottom, cropped at the sides. */
export default function NightForest() {
  return (
    <div className="night" aria-hidden="true">
      <svg className="night-sky" viewBox="0 0 1440 560" preserveAspectRatio="xMidYMin slice">
        <defs>
          <radialGradient id="moonglow">
            <stop offset="0" stopColor="#FFE9C2" stopOpacity="0.35" />
            <stop offset="1" stopColor="#FFE9C2" stopOpacity="0" />
          </radialGradient>
        </defs>
        {stars()}
        <circle cx={1210} cy={120} r={90} fill="url(#moonglow)" />
        <circle cx={1210} cy={120} r={34} fill="#FFF2DD" />
        <circle cx={1198} cy={112} r={5} fill="#EBDCC4" />
        <circle cx={1220} cy={132} r={7} fill="#EBDCC4" />
        <circle cx={1226} cy={106} r={3.5} fill="#EBDCC4" />
      </svg>
      <div className="night-glow" />
      <svg className="night-forest" viewBox="0 0 1440 340" preserveAspectRatio="xMidYMax slice">
        <defs>
          <radialGradient id="lampglow">
            <stop offset="0" stopColor="#F2C14E" stopOpacity="0.45" />
            <stop offset="1" stopColor="#F2C14E" stopOpacity="0" />
          </radialGradient>
        </defs>
        {row(FAR_ROW, 21)}
        {row(MID_ROW, 5)}
        <path d={ground(NEAR)} fill="#141C12" />
        <House />
        {TOADSTOOLS.map(toadstool)}
        {grass()}
      </svg>
    </div>
  );
}
