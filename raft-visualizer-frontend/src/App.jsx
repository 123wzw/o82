import { useState, useEffect, useRef, useCallback, useMemo } from 'react'
import { Canvas } from '@react-three/fiber'
import { OrbitControls } from '@react-three/drei'
import Scene from './components/Scene'
import Timeline from './components/Timeline'
import { useTimeTravel } from './hooks/useTimeTravel'
import './index.css'

const THROTTLE_MS = 80
const MAX_EVENTS = 50
const SKIP_EVENT_TYPES = new Set(['heartbeat'])

function App() {
  const [nodes, setNodes] = useState([])
  const [events, setEvents] = useState([])
  const [connected, setConnected] = useState(false)
  const [splitBrain, setSplitBrain] = useState(null)
  const wsRef = useRef(null)
  const commandCounter = useRef(0)

  const pendingNodesRef = useRef(new Map())
  const pendingEventsRef = useRef([])
  const rafIdRef = useRef(null)
  const lastFlushRef = useRef(0)

  const timeTravel = useTimeTravel(nodes)
  const {
    isReplayMode,
    currentTime,
    totalDuration,
    replayNodes,
    isPlaying,
    playbackSpeed,
    eventLog,
    enterReplayMode,
    exitReplayMode,
    seekToTime,
    togglePlay,
    setPlaybackSpeed,
  } = timeTravel

  const displayNodes = isReplayMode ? replayNodes : nodes

  const eventMarkers = useMemo(() => {
    if (totalDuration === 0) return []
    return eventLog
      .filter(e => {
        const type = e.event?.type || e.event?.event_type || ''
        return ['leader_elected', 'state_changed', 'split_brain_detected'].includes(type)
      })
      .slice(0, 50)
      .map(e => ({
        type: e.event?.type || e.event?.event_type || 'unknown',
        position: ((e.timestamp - (eventLog[0]?.timestamp || e.timestamp)) / totalDuration) * 100,
        label: e.event?.type || e.event?.event_type || 'unknown',
      }))
  }, [eventLog, totalDuration])

  const flushPendingUpdates = useCallback(() => {
    const now = performance.now()
    if (now - lastFlushRef.current < THROTTLE_MS) {
      rafIdRef.current = requestAnimationFrame(flushPendingUpdates)
      return
    }
    lastFlushRef.current = now

    if (pendingNodesRef.current.size > 0) {
      const updates = new Map(pendingNodesRef.current)
      pendingNodesRef.current.clear()

      setNodes(prev => {
        const newNodes = [...prev]
        for (const [nodeId, update] of updates) {
          const idx = newNodes.findIndex(n => n.id === nodeId)
          if (idx >= 0) {
            newNodes[idx] = { ...newNodes[idx], ...update }
          }
        }
        return newNodes
      })
    }

    if (pendingEventsRef.current.length > 0) {
      const newEvents = pendingEventsRef.current
      pendingEventsRef.current = []
      setEvents(prev => [...newEvents, ...prev].slice(0, MAX_EVENTS))
    }

    rafIdRef.current = requestAnimationFrame(flushPendingUpdates)
  }, [])

  useEffect(() => {
    rafIdRef.current = requestAnimationFrame(flushPendingUpdates)
    return () => {
      if (rafIdRef.current) {
        cancelAnimationFrame(rafIdRef.current)
      }
    }
  }, [flushPendingUpdates])

  const bufferNodeUpdate = useCallback((nodeId, update) => {
    const existing = pendingNodesRef.current.get(nodeId)
    if (existing) {
      Object.assign(existing, update)
      if (update.log) {
        existing.log = update.log
      }
    } else {
      pendingNodesRef.current.set(nodeId, { ...update })
    }
  }, [])

  const bufferEvent = useCallback((eventItem) => {
    pendingEventsRef.current.push(eventItem)
    if (pendingEventsRef.current.length > 20) {
      pendingEventsRef.current = pendingEventsRef.current.slice(-10)
    }
  }, [])

  const handleServerMessage = useCallback((data) => {
    const { event_type, data: eventData } = data
    const time = new Date().toLocaleTimeString()
    let eventDescription = ''
    const skipLog = SKIP_EVENT_TYPES.has(event_type)

    switch (event_type) {
      case 'initial_state':
        setNodes(eventData.nodes || [])
        eventDescription = 'Received initial cluster state'
        break

      case 'timeline_info':
        break

      case 'state_changed': {
        const update = { role: eventData.new_role, term: eventData.term }
        bufferNodeUpdate(eventData.node_id, update)
        if (!skipLog) {
          eventDescription = `Node ${eventData.node_id.slice(0, 8)}: ${eventData.old_role} → ${eventData.new_role} (Term ${eventData.term})`
        }
        break
      }

      case 'log_appended': {
        bufferNodeUpdate(eventData.node_id, { pendingLogEntry: eventData.entry })
        if (!skipLog) {
          eventDescription = `Log appended to ${eventData.node_id.slice(0, 8)}: ${eventData.entry.command}`
        }
        break
      }

      case 'leader_elected':
        eventDescription = `Leader elected: ${eventData.leader_id.slice(0, 8)} (Term ${eventData.term})`
        break

      case 'vote_requested':
        if (!skipLog) {
          eventDescription = `Vote requested by ${eventData.candidate_id.slice(0, 8)}`
        }
        break

      case 'vote_granted':
        if (!skipLog) {
          eventDescription = `${eventData.voter_id.slice(0, 8)} voted for ${eventData.candidate_id.slice(0, 8)}`
        }
        break

      case 'heartbeat':
        break

      case 'commit_updated': {
        bufferNodeUpdate(eventData.node_id, { commit_index: eventData.commit_index })
        if (!skipLog) {
          eventDescription = `Commit updated on ${eventData.node_id.slice(0, 8)}: ${eventData.commit_index}`
        }
        break
      }

      case 'split_brain_detected': {
        setSplitBrain({
          leaders: eventData.leaders,
          term: eventData.term,
          timestamp: Date.now(),
        })
        eventDescription = `⚠️ SPLIT BRAIN DETECTED! ${eventData.leaders.length} leaders`
        break
      }

      default:
        eventDescription = `Unknown event: ${event_type}`
    }

    if (eventDescription) {
      bufferEvent({ time, type: event_type, description: eventDescription })
    }
  }, [bufferNodeUpdate, bufferEvent])

  const connectWebSocket = useCallback(() => {
    const ws = new WebSocket('ws://localhost:8080/ws')

    ws.onopen = () => {
      console.log('WebSocket connected')
      setConnected(true)
    }

    ws.onmessage = (event) => {
      const data = JSON.parse(event.data)
      handleServerMessage(data)
    }

    ws.onclose = () => {
      console.log('WebSocket disconnected')
      setConnected(false)
      setTimeout(connectWebSocket, 3000)
    }

    ws.onerror = (error) => {
      console.error('WebSocket error:', error)
    }

    wsRef.current = ws
  }, [handleServerMessage])

  useEffect(() => {
    connectWebSocket()
    return () => {
      if (wsRef.current) {
        wsRef.current.close()
      }
    }
  }, [connectWebSocket])

  useEffect(() => {
    if (nodes.length === 0) return
    const hasPendingLogs = nodes.some(n => n.pendingLogEntry)
    if (!hasPendingLogs) return

    setNodes(prev => prev.map(node => {
      if (!node.pendingLogEntry) return node
      const { pendingLogEntry, ...rest } = node
      return {
        ...rest,
        log: [...(rest.log || []), pendingLogEntry],
      }
    }))
  }, [nodes])

  useEffect(() => {
    if (splitBrain && Date.now() - splitBrain.timestamp > 5000) {
      setSplitBrain(null)
    }
  }, [splitBrain])

  const addCommand = () => {
    commandCounter.current += 1
    if (wsRef.current && wsRef.current.readyState === WebSocket.OPEN) {
      wsRef.current.send(JSON.stringify({
        action: 'add_command',
        data: { command: `user_cmd_${commandCounter.current}` }
      }))
    }
  }

  const addNode = () => {
    if (wsRef.current && wsRef.current.readyState === WebSocket.OPEN) {
      wsRef.current.send(JSON.stringify({
        action: 'add_node'
      }))
    }
  }

  const simulatePartition = () => {
    if (displayNodes.length < 3) return
    const half = Math.floor(displayNodes.length / 2)
    const partition = displayNodes.slice(0, half).map(n => n.id)
    
    if (wsRef.current && wsRef.current.readyState === WebSocket.OPEN) {
      wsRef.current.send(JSON.stringify({
        action: 'simulate_partition',
        data: { partition }
      }))
    }
  }

  const healPartition = () => {
    if (wsRef.current && wsRef.current.readyState === WebSocket.OPEN) {
      wsRef.current.send(JSON.stringify({
        action: 'heal_partition'
      }))
    }
    setSplitBrain(null)
  }

  const getEventClass = (type) => {
    if (type.includes('state')) return 'state_changed'
    if (type.includes('log')) return 'log_appended'
    if (type.includes('leader')) return 'leader_elected'
    if (type.includes('heartbeat')) return 'heartbeat'
    if (type.includes('vote')) return 'vote'
    if (type.includes('split')) return 'split_brain'
    return ''
  }

  const isNodeInSplitBrain = (nodeId) => {
    return splitBrain?.leaders?.includes(nodeId) || false
  }

  return (
    <div className="app">
      <div className="canvas-container">
        <Canvas
          camera={{ position: [0, 8, 12], fov: 50 }}
          style={{ background: 'linear-gradient(to bottom, #0a0a0f, #1a1a2e)' }}
        >
          <ambientLight intensity={0.4} />
          <pointLight position={[10, 10, 10]} intensity={1} />
          <pointLight position={[-10, 10, -10]} intensity={0.5} color="#6366f1" />
          <Scene 
            nodes={displayNodes} 
            splitBrainLeaders={splitBrain?.leaders || []}
          />
          <OrbitControls
            enableDamping
            dampingFactor={0.05}
            minDistance={5}
            maxDistance={30}
          />
          <gridHelper args={[30, 30, '#2a2a4a', '#1a1a3a']} position={[0, -2, 0]} />
        </Canvas>
      </div>

      <div className="ui-overlay">
        <div className="header">
          <h1>Raft Consensus Visualizer</h1>
          <p>Interactive 3D visualization of the Raft consensus algorithm</p>
        </div>

        <div className="connection-status">
          <div className={`connection-dot ${connected ? 'connected' : ''}`}></div>
          <span>{connected ? 'Connected to cluster' : 'Connecting...'}</span>
        </div>

        <div className="debug-controls">
          <button className="btn" onClick={addCommand}>Send Command</button>
          <button className="btn btn-secondary" onClick={addNode}>Add Node</button>
          <button className="debug-btn danger" onClick={simulatePartition}>
            🔪 Simulate Partition
          </button>
          <button className="debug-btn success" onClick={healPartition}>
            🔗 Heal Partition
          </button>
        </div>

        <div className="controls">
          {!isReplayMode ? (
            <button className="btn" onClick={enterReplayMode}>
              🕰️ Enter Time Travel
            </button>
          ) : (
            <button className="btn btn-secondary" onClick={exitReplayMode}>
              ⏺️ Back to Live
            </button>
          )}
        </div>

        {isReplayMode && (
          <div className="replay-indicator">
            <span>🔄 Replay Mode - Changes are paused</span>
          </div>
        )}

        {splitBrain && (
          <div className="split-brain-alert">
            <h4>
              ⚠️ SPLIT BRAIN DETECTED!
            </h4>
            <p>
              {splitBrain.leaders.length} leaders in Term {splitBrain.term}. 
              Click "Heal Partition" to resolve.
            </p>
          </div>
        )}

        <div className="status-panel">
          <h3>Cluster Status ({displayNodes.length} nodes)</h3>
          {displayNodes.map((node, index) => (
            <div 
              key={node.id} 
              className={`node-status ${node.role?.toLowerCase()} ${isNodeInSplitBrain(node.id) ? 'split-brain' : ''}`}
            >
              <div className="node-status-header">
                <span className="node-id">Node {index + 1}</span>
                <span className={`node-role ${node.role?.toLowerCase()}`}>
                  {node.role}
                </span>
              </div>
              <div className="node-info">
                <span>Term: {node.term}</span>
                <span>Logs: {node.log?.length || 0}</span>
                <span>Commit: {node.commit_index || 0}</span>
              </div>
            </div>
          ))}
        </div>

        <div className="event-log">
          <h3>Event Log</h3>
          {events.slice(0, 15).map((event, index) => (
            <div key={index} className="event-item">
              <span className="event-time">{event.time}</span>
              <span className={`event-type ${getEventClass(event.type)}`}>
                [{event.type}]
              </span>
              <span>{event.description}</span>
            </div>
          ))}
        </div>

        <Timeline
          isReplayMode={isReplayMode}
          currentTime={currentTime}
          totalDuration={totalDuration}
          isPlaying={isPlaying}
          playbackSpeed={playbackSpeed}
          onSeek={seekToTime}
          onTogglePlay={togglePlay}
          onSpeedChange={setPlaybackSpeed}
          eventMarkers={eventMarkers}
        />
      </div>
    </div>
  )
}

export default App
