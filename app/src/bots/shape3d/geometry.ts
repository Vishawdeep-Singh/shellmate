// Builds the jelly body, finds where its eyes sit on its front, and makes it ripple over time.

import * as THREE from "three";

const SIZE = 1.7;
const EYE_HEIGHT = 0.15;
const EYE_GAP = 0.21;
const FORWARD = new THREE.Vector3(0, 0, 1);

export interface EyeSpot {
  position: THREE.Vector3;
  rotation: THREE.Euler;
}

export interface Jelly {
  geometry: THREE.BufferGeometry;
  restingShape: Float32Array;
  eyes: [EyeSpot, EyeSpot];
}

function lumpySphere(): THREE.BufferGeometry {
  const geometry = new THREE.IcosahedronGeometry(1, 5);
  const position = geometry.attributes.position;
  const point = new THREE.Vector3();
  for (let index = 0; index < position.count; index++) {
    point.fromBufferAttribute(position, index);
    const bump = 1 + 0.08 * Math.sin(point.x * 3 + 1) * Math.sin(point.y * 2.5) + 0.05 * Math.cos(point.z * 4);
    point.multiplyScalar(bump);
    point.y *= 0.92;
    position.setXYZ(index, point.x, point.y, point.z);
  }
  geometry.center();
  geometry.computeBoundingBox();
  const size = new THREE.Vector3();
  geometry.boundingBox!.getSize(size);
  const scale = SIZE / Math.max(size.x, size.y);
  geometry.scale(scale, scale, scale);
  geometry.computeBoundingBox();
  geometry.computeVertexNormals();
  return geometry;
}

function spotOnFront(mesh: THREE.Mesh, x: number, y: number): EyeSpot {
  const raycaster = new THREE.Raycaster(new THREE.Vector3(x, y, 10), new THREE.Vector3(0, 0, -1));
  const hit = raycaster.intersectObject(mesh)[0];
  const normal = hit?.face?.normal.clone() ?? FORWARD.clone();
  const position = hit?.point.clone() ?? new THREE.Vector3(x, y, 0.8);
  const rotation = new THREE.Euler().setFromQuaternion(new THREE.Quaternion().setFromUnitVectors(FORWARD, normal));
  return { position, rotation };
}

export function buildJelly(): Jelly {
  const geometry = lumpySphere();
  const halfHeight = (geometry.boundingBox!.max.y - geometry.boundingBox!.min.y) / 2;
  const probe = new THREE.Mesh(geometry);
  const y = EYE_HEIGHT * halfHeight;
  return {
    geometry,
    restingShape: Float32Array.from(geometry.attributes.position.array),
    eyes: [spotOnFront(probe, -EYE_GAP, y), spotOnFront(probe, EYE_GAP, y)],
  };
}

export function ripple(jelly: Jelly, time: number): void {
  const position = jelly.geometry.attributes.position;
  const rest = jelly.restingShape;
  for (let index = 0; index < position.count; index++) {
    const [x, y, z] = [rest[index * 3], rest[index * 3 + 1], rest[index * 3 + 2]];
    const wave = 1 + 0.035 * Math.sin(time * 3 + x * 4) * Math.cos(time * 2.3 + y * 5);
    position.setXYZ(index, x * wave, y * wave, z * wave);
  }
  position.needsUpdate = true;
  jelly.geometry.computeVertexNormals();
}
