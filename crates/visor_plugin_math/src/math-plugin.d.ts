declare function random(amount: number): number;
declare function radians(degrees: number): number;
declare function degrees(radians: number): number;
declare function lerp(start: number, stop: number, amount: number): number;
declare function norm(value: number, start: number, stop: number): number;
declare function map(
  value: number,
  start1: number,
  stop1: number,
  start2: number,
  stop2: number,
): number;
declare function constrain(value: number, min: number, max: number): number;
declare function noise(x: number, y?: number, z?: number): number;

declare function createVector(): Vector;
declare function createVector(x: number): Vector;
declare function createVector(x: number, y: number): Vector;
declare function createVector(x: number, y: number, z: number): Vector;
declare function createVector(
  x: number,
  y: number,
  z: number,
  w: number,
): Vector;
declare function createVector(components: VectorComponents): Vector;
declare function createVector(vector: Vector): Vector;

type VectorComponents =
  | [number]
  | [number, number]
  | [number, number, number]
  | [number, number, number, number];

interface Vector {
  x: number;
  y: number;
  z: number;
  w: number;

  add(x: number): this;
  add(x: number, y: number): this;
  add(x: number, y: number, z: number): this;
  add(x: number, y: number, z: number, w: number): this;
  add(components: VectorComponents): this;
  add(vector: Vector): this;

  sub(x: number): this;
  sub(x: number, y: number): this;
  sub(x: number, y: number, z: number): this;
  sub(x: number, y: number, z: number, w: number): this;
  sub(components: VectorComponents): this;
  sub(vector: Vector): this;

  mult(s: number): this;

  div(s: number): this;

  normalize(): this;

  rotate(radians: number): this;

  heading(): number;

  len(): number;
  lenSquared(): number;

  dist(vector: Vector): number;
}
