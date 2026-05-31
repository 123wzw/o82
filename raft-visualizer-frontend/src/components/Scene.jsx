import { useRef, useMemo, memo } from 'react'
import * as THREE from 'three'
import ServerNode from './ServerNode'
import LogParticles from './LogParticles'
import ConnectionLines from './ConnectionLines'

function Scene({ nodes, splitBrainLeaders = [] }) {
  const groupRef = useRef()

  const nodePositions = useMemo(() => {
    const positions = []
    const radius = 5
    const count = Math.max(nodes.length, 5)
    
    for (let i = 0; i < count; i++) {
      const angle = (i / count) * Math.PI * 2 - Math.PI / 2
      positions.push({
        x: Math.cos(angle) * radius,
        y: 0,
        z: Math.sin(angle) * radius,
      })
    }
    return positions
  }, [nodes.length])

  const leaderId = useMemo(() => {
    const leader = nodes.find(n => n.role === 'Leader')
    return leader?.id
  }, [nodes])

  const nodeCount = nodes.length

  return (
    <group ref={groupRef}>
      <ConnectionLines
        nodeCount={nodeCount}
        positions={nodePositions}
        leaderId={leaderId}
      />
      
      {nodes.map((node, index) => (
        <ServerNode
          key={node.id}
          nodeId={node.id}
          role={node.role}
          term={node.term}
          logLength={node.log?.length || 0}
          commitIndex={node.commit_index || 0}
          position={nodePositions[index]}
          index={index}
          isInSplitBrain={splitBrainLeaders.includes(node.id)}
        />
      ))}

      <LogParticles
        nodeCount={nodeCount}
        nodePositions={nodePositions}
        leaderId={leaderId}
      />

      <fog attach="fog" args={['#0a0a0f', 10, 35]} />
    </group>
  )
}

export default memo(Scene)
