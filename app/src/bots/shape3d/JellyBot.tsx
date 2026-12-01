// One animated jelly bot: a glossy rippling blob with bead eyes, floating and doing tricks.

import { useFrame } from "@react-three/fiber";
import { useEffect, useMemo, useRef, type RefObject } from "react";
import type * as THREE from "three";
import { buildJelly, ripple } from "./geometry";
import { TRICK_KINDS, TRICKS, idlePose, settle, type Pose, type TrickKind } from "./motion";

export interface TrickTrigger {
  kind: TrickKind;
  id: number;
}

const INK = "#16121b";

function randomTrick(): TrickKind {
  return TRICK_KINDS[Math.floor(Math.random() * TRICK_KINDS.length)];
}

function BeadEye({ eyeRef }: { eyeRef: RefObject<THREE.Group | null> }) {
  return (
    <group ref={eyeRef}>
      <mesh scale={[1, 1.15, 0.5]}>
        <sphereGeometry args={[0.1, 32, 24]} />
        <meshPhysicalMaterial color={INK} roughness={0.1} clearcoat={1} />
      </mesh>
      <mesh position={[-0.035, 0.04, 0.05]}>
        <sphereGeometry args={[0.028, 12, 8]} />
        <meshBasicMaterial color="#ffffff" />
      </mesh>
    </group>
  );
}

export function JellyBot({ color, trigger }: { color: string; trigger: TrickTrigger | null }) {
  const jelly = useMemo(() => buildJelly(), []);
  useEffect(() => () => jelly.geometry.dispose(), [jelly]);

  const root = useRef<THREE.Group>(null);
  const body = useRef<THREE.Group>(null);
  const eyes = useRef<THREE.Group>(null);
  const leftEye = useRef<THREE.Group>(null);
  const rightEye = useRef<THREE.Group>(null);

  const pending = useRef<TrickKind | null>("jump");
  const active = useRef<{ kind: TrickKind; start: number } | null>(null);
  const nextTrick = useRef(5);
  const shown = useRef<Pose>(idlePose(0));

  useEffect(() => {
    if (trigger) pending.current = trigger.kind;
  }, [trigger]);

  useFrame(({ clock }, seconds) => {
    const time = clock.elapsedTime;
    if (pending.current) {
      active.current = { kind: pending.current, start: time };
      pending.current = null;
    }
    if (!active.current && time > nextTrick.current) {
      active.current = { kind: randomTrick(), start: time };
    }

    const target = idlePose(time);
    if (active.current) {
      const trick = TRICKS[active.current.kind];
      const progress = (time - active.current.start) / trick.duration;
      if (progress >= 1) {
        active.current = null;
        nextTrick.current = time + 3 + Math.random() * 4;
      } else {
        trick.apply(target, progress);
      }
    }
    settle(shown.current, target, Math.min(seconds, 0.1));
    const pose = shown.current;

    if (!root.current || !body.current) return;
    root.current.position.set(pose.x, pose.y, 0);
    root.current.rotation.set(pose.rotX, pose.rotY, pose.rotZ);
    const width = 1 / Math.sqrt(pose.stretch);
    body.current.scale.set(width, pose.stretch, width);
    eyes.current?.position.set(pose.gaze * 0.05, pose.eyeLift, 0);
    leftEye.current?.scale.set(1, pose.eyeOpen, 1);
    rightEye.current?.scale.set(1, pose.eyeOpen, 1);
    ripple(jelly, time);
  });

  return (
    <group
      ref={root}
      onClick={(event) => {
        event.stopPropagation();
        pending.current = randomTrick();
      }}
    >
      <group ref={body}>
        <mesh geometry={jelly.geometry}>
          <meshPhysicalMaterial color={color} roughness={0.18} clearcoat={1} clearcoatRoughness={0.08} />
        </mesh>
        <group ref={eyes}>
          {[
            { spot: jelly.eyes[0], ref: leftEye },
            { spot: jelly.eyes[1], ref: rightEye },
          ].map(({ spot, ref }, index) => (
            <group key={index} position={spot.position} rotation={spot.rotation}>
              <BeadEye eyeRef={ref} />
            </group>
          ))}
        </group>
      </group>
    </group>
  );
}
