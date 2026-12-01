// A jelly bot as a live 3D scene: soft studio light for reflections, a colored glow, a contact shadow, and drag to turn it.

import { ContactShadows, Environment, Lightformer, PresentationControls } from "@react-three/drei";
import { Canvas } from "@react-three/fiber";
import type { CSSProperties } from "react";
import { JellyBot, type TrickTrigger } from "./JellyBot";

interface Bot3DProps {
  color: string;
  size: number;
  trigger?: TrickTrigger | null;
}

export function Bot3D({ color, size, trigger = null }: Bot3DProps) {
  const stageStyle = { width: size, height: size, "--glow": color } as CSSProperties;
  return (
    <div className="bot-stage" style={stageStyle} title="Drag to turn me, click for a trick">
      <Canvas dpr={[1, 2]} camera={{ position: [0, 0.2, 6.2], fov: 30 }}>
        <ambientLight intensity={0.5} />
        <directionalLight position={[3, 5, 4]} intensity={1.6} />
        <directionalLight position={[-4, 1, -3]} intensity={1.4} color={color} />
        <Environment resolution={256}>
          <Lightformer form="rect" intensity={3} position={[0, 4, 3]} scale={[6, 2, 1]} />
          <Lightformer form="rect" intensity={1.5} position={[-5, 1, 2]} rotation-y={Math.PI / 2} scale={[4, 3, 1]} />
          <Lightformer form="rect" intensity={1.5} position={[5, 1, 2]} rotation-y={-Math.PI / 2} scale={[4, 3, 1]} />
          <Lightformer form="ring" intensity={2} color={color} position={[0, -2, -4]} scale={3} />
        </Environment>
        <PresentationControls global={false} cursor snap polar={[-0.4, 0.4]} azimuth={[-1.2, 1.2]}>
          <JellyBot color={color} trigger={trigger} />
        </PresentationControls>
        <ContactShadows position={[0, -1.25, 0]} opacity={0.5} scale={5} blur={2.6} far={3} color={color} />
      </Canvas>
    </div>
  );
}
