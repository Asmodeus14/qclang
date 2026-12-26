/** Smaller than any amplitude that matters, larger than rounding errors. */
const NOISE = 1e-10;

/** `50%`, or with `≈` if two decimals are not the whole number. */
export function percent(probability: number): string {
  const value = probability * 100;
  const short = Number(value.toFixed(4));
  if (short > 0 && Math.abs(value - short) < 1e-9) return `${short}%`;
  if (value < 0.01) return "< 0.01%";
  if (value > 99.99) return "> 99.99%";
  return `≈ ${value.toFixed(2)}%`;
}

interface Exact {
  /** The number is `factor * √root / (half * √2 if odd)`. */
  factor: number;
  root: number;
  half: number;
  odd: boolean;
}

/** The square root that a positive number is, if it is a simple one: circuits are full of 1/√2. */
function exact(value: number): Exact | null {
  for (let power = 0; power <= 8; power++) {
    const scaled = value * value * 2 ** power;
    let root = Math.round(scaled);
    if (root < 1 || root > 64 || Math.abs(scaled - root) > NOISE) continue;
    let factor = 1;
    for (let n = 7; n > 1; n--) {
      while (root % (n * n) === 0) {
        root /= n * n;
        factor *= n;
      }
    }
    return { factor, root, half: 2 ** Math.floor(power / 2), odd: power % 2 === 1 };
  }
  return null;
}

function above({ factor, root }: Exact, imaginary: boolean): string {
  const rest = `${imaginary ? "i" : ""}${root > 1 ? `√${root}` : ""}`;
  return factor > 1 || rest === "" ? `${factor}${rest}` : rest;
}

function below({ half, odd }: Exact): string {
  if (!odd) return half === 1 ? "" : `/${half}`;
  return half === 1 ? "/√2" : `/(${half}√2)`;
}

/** `1/√2`, `(1 − i)/2` or, if there is no such form, `≈ 0.8536 + 0.3536i`. */
export function amplitude(re: number, im: number): string {
  const [x, y] = [re, im].map((part) => (Math.abs(part) < NOISE ? 0 : Math.abs(part)));
  const minus = (part: number) => (part < 0 ? "−" : "");
  const between = im < 0 ? " − " : " + ";
  if (x === 0 && y === 0) return "0";
  const [a, b] = [x === 0 ? null : exact(x), y === 0 ? null : exact(y)];
  if ((x !== 0 && !a) || (y !== 0 && !b)) {
    if (y === 0) return `≈ ${minus(re)}${x.toFixed(4)}`;
    if (x === 0) return `≈ ${minus(im)}${y.toFixed(4)}i`;
    return `≈ ${minus(re)}${x.toFixed(4)}${between}${y.toFixed(4)}i`;
  }
  if (a && b) {
    const same = below(a) === below(b) && below(a) !== "";
    if (same) return `(${minus(re)}${above(a, false)}${between}${above(b, true)})${below(a)}`;
    return `${minus(re)}${above(a, false)}${below(a)}${between}${above(b, true)}${below(b)}`;
  }
  if (a) return `${minus(re)}${above(a, false)}${below(a)}`;
  return `${minus(im)}${above(b!, true)}${below(b!)}`;
}

/** The angle of an amplitude in degrees, from 0 up to 360. */
export function phase(re: number, im: number): number {
  const angle = (Math.atan2(im, re) * 180) / Math.PI;
  const whole = Number(angle.toFixed(2));
  return whole < 0 ? whole + 360 : whole === 0 ? 0 : whole;
}
