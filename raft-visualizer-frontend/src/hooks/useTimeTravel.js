import { useState, useRef, useCallback, useEffect } from 'react'

const createInitialNodeState = (nodeId) => ({
  id: nodeId,
  role: 'Follower',
  term: 0,
  commit_index: 0,
  log: [],
})

const getEventType = (event) => {
  if (event.event_type) return event.event_type
  if (event.type) return event.type
  if (event.StateChanged) return 'state_changed'
  if (event.LogAppended) return 'log_appended'
  if (event.LeaderElected) return 'leader_elected'
  if (event.CommitUpdated) return 'commit_updated'
  if (event.VoteRequested) return 'vote_requested'
  if (event.VoteGranted) return 'vote_granted'
  if (event.Heartbeat) return 'heartbeat'
  if (event.SplitBrainDetected) return 'split_brain_detected'
  return 'unknown'
}

const getEventData = (event) => {
  if (event.data) return event.data
  if (event.StateChanged) return event.StateChanged
  if (event.LogAppended) return event.LogAppended
  if (event.LeaderElected) return event.LeaderElected
  if (event.CommitUpdated) return event.CommitUpdated
  if (event.VoteRequested) return event.VoteRequested
  if (event.VoteGranted) return event.VoteGranted
  if (event.Heartbeat) return event.Heartbeat
  if (event.SplitBrainDetected) return event.SplitBrainDetected
  return event
}

const replayEvent = (state, event) => {
  const event_type = getEventType(event)
  const data = getEventData(event)

  switch (event_type) {
    case 'state_changed': {
      const nodeIdx = state.findIndex(n => n.id === String(data.node_id))
      if (nodeIdx >= 0) {
        state[nodeIdx] = {
          ...state[nodeIdx],
          role: data.new_role || data.newRole,
          term: data.term,
        }
      }
      break
    }
    case 'log_appended': {
      const nodeIdx = state.findIndex(n => n.id === String(data.node_id))
      if (nodeIdx >= 0) {
        state[nodeIdx] = {
          ...state[nodeIdx],
          log: [...state[nodeIdx].log, data.entry],
        }
      }
      break
    }
    case 'commit_updated': {
      const nodeIdx = state.findIndex(n => n.id === String(data.node_id))
      if (nodeIdx >= 0) {
        state[nodeIdx] = {
          ...state[nodeIdx],
          commit_index: data.commit_index,
        }
      }
      break
    }
  }
  return [...state]
}

export function useTimeTravel() {
  const [isReplayMode, setIsReplayMode] = useState(false)
  const [currentTime, setCurrentTime] = useState(0)
  const [totalDuration, setTotalDuration] = useState(60000)
  const [replayNodes, setReplayNodes] = useState([])
  const [eventLog, setEventLog] = useState([])
  const [isPlaying, setIsPlaying] = useState(false)
  const [playbackSpeed, setPlaybackSpeed] = useState(1)
  
  const initialStateRef = useRef([])
  const startTimeRef = useRef(Date.now())
  const playIntervalRef = useRef(null)

  const loadEventLog = useCallback(async () => {
    try {
      const [timelineRes, eventsRes, stateRes] = await Promise.all([
        fetch('/api/timeline'),
        fetch('/api/events'),
        fetch('/api/state'),
      ])

      const timelineData = await timelineRes.json()
      const eventsData = await eventsRes.json()
      const stateData = await stateRes.json()

      startTimeRef.current = timelineData.start_time || Date.now() - 60000
      setTotalDuration(timelineData.duration_ms || 60000)
      setEventLog(eventsData.events || [])
      initialStateRef.current = stateData.nodes || []
      
    } catch (error) {
      console.error('Failed to load event log:', error)
    }
  }, [])

  const enterReplayMode = useCallback(async () => {
    await loadEventLog()
    setIsReplayMode(true)
    setCurrentTime(0)
    setIsPlaying(false)
    
    const initialState = initialStateRef.current.map(n => ({
      id: String(n.id),
      role: n.role || 'Follower',
      term: n.term || 0,
      commit_index: n.commit_index || 0,
      log: n.log || [],
    }))
    setReplayNodes(initialState)
  }, [loadEventLog])

  const exitReplayMode = useCallback(() => {
    setIsReplayMode(false)
    setIsPlaying(false)
    if (playIntervalRef.current) {
      clearInterval(playIntervalRef.current)
      playIntervalRef.current = null
    }
  }, [])

  const seekToTime = useCallback((targetTime) => {
    if (initialStateRef.current.length === 0) return

    const targetTimestamp = startTimeRef.current + targetTime
    
    let state = initialStateRef.current.map(n => ({
      id: String(n.id),
      role: n.role || 'Follower',
      term: n.term || 0,
      commit_index: n.commit_index || 0,
      log: n.log || [],
    }))

    for (const timedEvent of eventLog) {
      if (timedEvent.timestamp > targetTimestamp) break
      state = replayEvent(state, timedEvent.event)
    }

    setReplayNodes(state)
    setCurrentTime(targetTime)
  }, [eventLog])

  const togglePlay = useCallback(() => {
    if (isPlaying) {
      if (playIntervalRef.current) {
        clearInterval(playIntervalRef.current)
        playIntervalRef.current = null
      }
      setIsPlaying(false)
    } else {
      setIsPlaying(true)
      playIntervalRef.current = setInterval(() => {
        setCurrentTime(prev => {
          const nextTime = prev + 50 * playbackSpeed
          if (nextTime >= totalDuration) {
            clearInterval(playIntervalRef.current)
            playIntervalRef.current = null
            setIsPlaying(false)
            return totalDuration
          }
          return nextTime
        })
      }, 50)
    }
  }, [isPlaying, playbackSpeed, totalDuration])

  useEffect(() => {
    if (isReplayMode && eventLog.length > 0) {
      seekToTime(currentTime)
    }
  }, [currentTime, isReplayMode, seekToTime])

  useEffect(() => {
    return () => {
      if (playIntervalRef.current) {
        clearInterval(playIntervalRef.current)
      }
    }
  }, [])

  return {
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
    setCurrentTime,
  }
}
