import { useRef, useMemo, memo } from 'react'
import { useFrame } from '@react-three/fiber'
import * as THREE from 'three'

function ConnectionLines({ nodeCount, positions, leaderId }) {
  const linesRef = useRef()

  const { linePositions, lineColors } = useMemo(() => {
    const points = []
    const colors = []

    for (let i = 0; i < nodeCount; i++) {
      for (let j = i + 1; j < nodeCount; j++) {
        const pos1 = positions[i]
        const pos2 = positions[j]

        if (pos1 && pos2) {
          points.push(pos1.x, pos1.y + 0.5, pos1.z)
          points.push(pos2.x, pos2.y + 0.5, pos2.z)

          const isLeaderLine = false
          const color = new THREE.Color()
          color.setHSL(0.65, 0.5, 0.3)
          colors.push(color.r, color.g, color.b)
          colors.push(color.r, color.g, color.b)
        }
      }
    }

    return {
      linePositions: new Float32Array(points),
      lineColors: new Float32Array(colors),
    }
  }, [nodeCount, positions])

  useFrame((state) => {
    if (linesRef.current) {
      const material = linesRef.current.material
      material.opacity = 0.3 + Math.sin(state.clock.elapsedTime * 2) * 0.1
    }
  })

  if (linePositions.length === 0) return null

  return (
    <lineSegments ref={linesRef}>
      <bufferGeometry>
        <bufferAttribute
          attach="attributes-position"
          count={linePositions.length / 3}
          array={linePositions}
          itemSize={3}
        />
        <bufferAttribute
          attach="attributes-color"
          count={lineColors.length / 3}
          array={lineColors}
          itemSize={3}
        />
      </bufferGeometry>
      <lineBasicMaterial
        vertexColors
        transparent
        opacity={0.4}
        linewidth={1}
      />
    </lineSegments>
  )
}

export default memo(ConnectionLines)
