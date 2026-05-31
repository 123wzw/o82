import { useRef, useMemo, memo } from 'react'
import { useFrame } from '@react-three/fiber'
import * as THREE from 'three'
import { Float, Text } from '@react-three/drei'

const COLORS = Object.freeze({
  Leader: '#fbbf24',
  Candidate: '#f97316',
  Follower: '#22c55e',
  SplitBrain: '#ef4444',
})

const LED_POSITIONS = [-0.35, -0.15, 0.05, 0.25]

function ServerNode({ nodeId, role, term, logLength, commitIndex, position, index, isInSplitBrain = false }) {
  const groupRef = useRef()
  const glowRef = useRef()
  const splitBrainGlowRef = useRef()
  const rotationRef = useRef(0)
  const ledRefs = useRef([])

  const primaryColor = isInSplitBrain ? COLORS.SplitBrain : (COLORS[role] || '#6366f1')

  const activeLeds = useMemo(() => (logLength % 4) + 1, [logLength])

  useFrame((state, delta) => {
    if (groupRef.current) {
      rotationRef.current += delta * 0.2
      groupRef.current.position.y = position.y + Math.sin(rotationRef.current) * 0.05
    }

    if (glowRef.current) {
      const pulse = 1 + Math.sin(state.clock.elapsedTime * 3) * 0.2
      glowRef.current.scale.setScalar(pulse)
      glowRef.current.material.opacity = 0.3 + Math.sin(state.clock.elapsedTime * 2) * 0.1
    }

    if (splitBrainGlowRef.current) {
      if (isInSplitBrain) {
        const splitPulse = 1 + Math.sin(state.clock.elapsedTime * 8) * 0.3
        splitBrainGlowRef.current.scale.setScalar(1.5 + splitPulse * 0.5)
        splitBrainGlowRef.current.material.opacity = 0.4 + Math.sin(state.clock.elapsedTime * 6) * 0.3
      } else {
        splitBrainGlowRef.current.scale.setScalar(0)
        splitBrainGlowRef.current.material.opacity = 0
      }
    }
  })

  return (
    <group ref={groupRef} position={[position.x, position.y, position.z]}>
      <mesh ref={splitBrainGlowRef}>
        <sphereGeometry args={[1.8, 16, 16]} />
        <meshBasicMaterial
          color="#ef4444"
          transparent
          opacity={0}
          side={THREE.BackSide}
        />
      </mesh>

      <mesh ref={glowRef}>
        <sphereGeometry args={[1.2, 16, 16]} />
        <meshBasicMaterial
          color={primaryColor}
          transparent
          opacity={0.3}
          side={THREE.BackSide}
        />
      </mesh>

      <mesh position={[0, 0, 0]} castShadow>
        <boxGeometry args={[1, 1.5, 0.8]} />
        <meshStandardMaterial
          color="#1a1a2e"
          metalness={0.8}
          roughness={0.2}
        />
      </mesh>

      <mesh position={[0, 0.8, 0]} castShadow>
        <boxGeometry args={[1.1, 0.2, 0.9]} />
        <meshStandardMaterial
          color={primaryColor}
          metalness={0.5}
          roughness={0.3}
          emissive={primaryColor}
          emissiveIntensity={0.3}
        />
      </mesh>

      <mesh position={[0, 0.92, 0]}>
        <cylinderGeometry args={[0.05, 0.05, 0.15, 8]} />
        <meshStandardMaterial
          color={primaryColor}
          emissive={primaryColor}
          emissiveIntensity={1}
        />
      </mesh>

      {LED_POSITIONS.map((x, i) => (
        <mesh key={i} position={[x, 0.5, 0.41]}>
          <planeGeometry args={[0.08, 0.08]} />
          <meshBasicMaterial
            color={i < activeLeds ? primaryColor : '#333'}
          />
        </mesh>
      ))}

      <Float speed={1} rotationIntensity={0} floatIntensity={0.5}>
        <Text
          position={[0, 1.8, 0]}
          fontSize={0.3}
          color="white"
          anchorX="center"
          anchorY="middle"
        >
          {`Node ${index + 1}`}
        </Text>
      </Float>

      <Text
        position={[0, -1.2, 0]}
        fontSize={0.15}
        color={primaryColor}
        anchorX="center"
        anchorY="middle"
      >
        {role?.toUpperCase() || 'FOLLOWER'}
      </Text>

      <Text
        position={[0, -1.5, 0]}
        fontSize={0.12}
        color="#888"
        anchorX="center"
        anchorY="middle"
      >
        {`Term: ${term || 0} | Logs: ${logLength}`}
      </Text>

      {role === 'Leader' && (
        <mesh position={[0, 2, 0]}>
          <coneGeometry args={[0.2, 0.4, 4]} />
          <meshStandardMaterial
            color="#fbbf24"
            emissive="#fbbf24"
            emissiveIntensity={0.5}
          />
        </mesh>
      )}

      {role === 'Candidate' && (
        <group>
          {[0, 1, 2].map((i) => (
            <mesh
              key={i}
              position={[
                Math.cos((i / 3) * Math.PI * 2) * 1.5,
                1,
                Math.sin((i / 3) * Math.PI * 2) * 1.5,
              ]}
            >
              <sphereGeometry args={[0.1, 8, 8]} />
              <meshBasicMaterial color="#f97316" />
            </mesh>
          ))}
        </group>
      )}
    </group>
  )
}

export default memo(ServerNode)
