export function createVector(
  value: number | VectorComponents | Vector = 0,
  y: number = 0,
  z: number = 0,
  w: number = 0,
): Vector {
  if (typeof value === "number") {
    return new Vector(value, y, z, w);
  }

  if ("x" in value) {
    return new Vector(value.x, value.y, value.z, value.w);
  }

  return new Vector(value[0], value[1] ?? 0, value[2] ?? 0, value[3] ?? 0);
}

export class Vector {
  x: number;
  y: number;
  z: number;
  w: number;

  constructor(x: number, y: number, z: number, w: number) {
    this.x = x;
    this.y = y;
    this.z = z;
    this.w = w;
  }

  add(
    value: number | VectorComponents | Vector,
    y: number = 0,
    z: number = 0,
    w: number = 0,
  ): this {
    if (typeof value === "number") {
      this.x += value;
      this.y += y;
      this.z += z;
      this.w += w;

      return this;
    }

    if ("x" in value) {
      this.x += value.x;
      this.y += value.y;
      this.z += value.z;
      this.w += value.w;

      return this;
    }

    this.x += value[0];
    this.y += value[1] ?? 0;
    this.z += value[2] ?? 0;
    this.w += value[3] ?? 0;

    return this;
  }

  sub(
    value: number | VectorComponents | Vector,
    y: number = 0,
    z: number = 0,
    w: number = 0,
  ): this {
    if (typeof value === "number") {
      this.x -= value;
      this.y -= y;
      this.z -= z;
      this.w -= w;

      return this;
    }

    if ("x" in value) {
      this.x -= value.x;
      this.y -= value.y;
      this.z -= value.z;
      this.w -= value.w;

      return this;
    }

    this.x -= value[0];
    this.y -= value[1] ?? 0;
    this.z -= value[2] ?? 0;
    this.w -= value[3] ?? 0;

    return this;
  }

  mult(s: number): this {
    this.x *= s;
    this.y *= s;
    this.z *= s;
    this.w *= s;

    return this;
  }

  div(s: number): this {
    this.x /= s;
    this.y /= s;
    this.z /= s;
    this.w /= s;

    return this;
  }

  normalize(): this {
    const magnitude = Math.hypot(this.x, this.y, this.z, this.w);

    if (magnitude === 0) {
      return this;
    }

    return this.div(magnitude);
  }

  rotate(radians: number): this {
    const x = this.x * Math.cos(radians) - this.y * Math.sin(radians);
    const y = this.x * Math.sin(radians) + this.y * Math.cos(radians);

    this.x = x;
    this.y = y;

    return this;
  }

  heading(): number {
    return Math.atan2(this.y, this.x);
  }

  len(): number {
    return Math.hypot(this.x, this.y, this.z, this.w);
  }

  lenSquared(): number {
    return (
      this.x * this.x + this.y * this.y + this.z * this.z + this.w * this.w
    );
  }

  dist(vector: Vector): number {
    return Math.hypot(
      this.x - vector.x,
      this.y - vector.y,
      this.z - vector.z,
      this.w - vector.w,
    );
  }
}

globalThis.createVector = createVector;
