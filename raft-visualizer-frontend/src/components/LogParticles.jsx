import { useRef, useMemo, memo } from 'react'
import { useFrame } from '@react-three/fiber'
import * as THREE from 'three'

const PARTICLE_COUNT = 30
const _color = new THREE.Color()

function LogParticles({ nodeCount, nodePositions, leaderId }) {
  const particlesRef = useRef()
  const particleData = useRef([])

  useFrame((state, delta) => {
    if (!particlesRef.current || nodePositions.length < 2) return

    const positions = particlesRef.current.geometry.attributes.position.array
    const colors = particlesRef.current.geometry.attributes.color.array

    for (let i = 0; i < particleData.current.length; i++) {
      const particle = particleData.current[i]
      particle.progress += delta * (0.3 + particle.speed)

      if (particle.progress >= 1) {
        particle.progress = 0
        particle.startNode = particle.endNode
        particle.endNode = Math.floor(Math.random() * nodePositions.length)
        if (particle.endNode === particle.startNode) {
          particle.endNode = (particle.endNode + 1) % nodePositions.length
        }
      }

      const startPos = nodePositions[particle.startNode] || { x: 0, y: 0, z: 0 }
      const endPos = nodePositions[particle.endNode] || { x: 0, y: 0, z: 0 }

      const t = particle.progress
      const easeT = t < 0.5 ? 2 * t * t : -1 + (4 - 2 * t) * t

      const heightOffset = Math.sin(t * Math.PI) * 2

      positions[i * 3] = startPos.x + (endPos.x - startPos.x) * easeT
      positions[i * 3 + 1] = startPos.y + heightOffset + 1
      positions[i * 3 + 2] = startPos.z + (endPos.z - startPos.z) * easeT

      if (particle.startNode === particle.leaderIdx || particle.endNode === particle.leaderIdx) {
        _color.setHSL(0.12, 1, 0.6)
      } else {
        _color.setHSL(0.6, 0.8, 0.6)
      }
      colors[i * 3] = _color.r
      colors[i * 3 + 1] = _color.g
      colors[i * 3 + 2] = _color.b
    }

    particlesRef.current.geometry.attributes.position.needsUpdate = true
    particlesRef.current.geometry.attributes.color.needsUpdate = true
  })

  const { positions, colors } = useMemo(() => {
    const count = PARTICLE_COUNT
    const positions = new Float32Array(count * 3)
    const colors = new Float32Array(count * 3)

    const leaderIdx = -1

    particleData.current = []
    for (let i = 0; i < count; i++) {
      const startNode = Math.floor(Math.random() * Math.max(nodePositions.length, 1))
      let endNode = (startNode + 1) % Math.max(nodePositions.length, 1)

      particleData.current.push({
        progress: Math.random(),
        startNode,
        endNode,
        speed: 0.1 + Math.random() * 0.4,
        leaderIdx,
      })

      positions[i * 3] = 0
      positions[i * 3 + 1] = 0
      positions[i * 3 + 2] = 0

      colors[i * 3] = 0.4
      colors[i * 3 + 1] = 0.4
      colors[i * 3 + 2] = 1
    }

    return { positions, colors }
  }, [nodePositions.length])

  useMemo(() => {
    const lIdx = nodePositions.findIndex ? 
      nodePositions.findIndex((_, i) => {
        return false
      }) : -1
    
    for (const p of particleData.current) {
      p.leaderIdx = -1
    }
  }, [leaderId, nodePositions.length])

  return (
    <points ref={particlesRef}>
      <bufferGeometry>
        <bufferAttribute
          attach="attributes-position"
          count={PARTICLE_COUNT}
          array={positions}
          itemSize={3}
        />
        <bufferAttribute
          attach="attributes-color"
          count={PARTICLE_COUNT}
          array={colors}
          itemSize={3}
        />
      </bufferGeometry>
      <pointsMaterial
        size={0.15}
        vertexColors
        transparent
        opacity={0.8}
        sizeAttenuation
        blending={THREE.AdditiveBlending}
      />
    </points>
  )
}

export default memo(LogParticles)
