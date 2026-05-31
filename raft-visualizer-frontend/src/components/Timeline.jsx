import { memo } from 'react'

function formatTime(ms) {
  const seconds = Math.floor(ms / 1000)
  const minutes = Math.floor(seconds / 60)
  const secs = seconds % 60
  const millis = Math.floor((ms % 1000) / 10)
  return `${minutes.toString().padStart(2, '0')}:${secs.toString().padStart(2, '0')}.${millis.toString().padStart(2, '0')}`
}

function Timeline({
  isReplayMode,
  currentTime,
  totalDuration,
  isPlaying,
  playbackSpeed,
  onSeek,
  onTogglePlay,
  onSpeedChange,
  eventMarkers,
}) {
  const percentage = totalDuration > 0 ? (currentTime / totalDuration) * 100 : 0

  return (
    <div className="timeline-panel">
      <div className="timeline-header">
        <span className="timeline-title">Time Travel Debugger</span>
        <span className="timeline-mode">
          {isReplayMode ? '🔄 Replay Mode' : '⏺ Live Mode'}
        </span>
      </div>

      <div className="timeline-controls">
        <button 
          className="timeline-btn"
          onClick={onTogglePlay}
          disabled={!isReplayMode}
        >
          {isPlaying ? '⏸' : '▶'}
        </button>

        <button
          className="timeline-btn"
          onClick={() => onSeek(0)}
          disabled={!isReplayMode}
        >
          ⏮
        </button>

        <div className="timeline-slider-container">
          <div className="timeline-markers">
            {eventMarkers?.slice(0, 50).map((marker, i) => (
              <div
                key={i}
                className={`timeline-marker ${marker.type}`}
                style={{ left: `${marker.position}%` }}
                title={marker.label}
              />
            ))}
          </div>
          <input
            type="range"
            min={0}
            max={totalDuration || 100}
            value={currentTime}
            onChange={(e) => onSeek(Number(e.target.value))}
            className="timeline-slider"
            disabled={!isReplayMode}
          />
          <div 
            className="timeline-progress"
            style={{ width: `${percentage}%` }}
          />
        </div>

        <select
          className="timeline-speed"
          value={playbackSpeed}
          onChange={(e) => onSpeedChange(Number(e.target.value))}
          disabled={!isReplayMode}
        >
          <option value={0.25}>0.25x</option>
          <option value={0.5}>0.5x</option>
          <option value={1}>1x</option>
          <option value={2}>2x</option>
          <option value={4}>4x</option>
        </select>
      </div>

      <div className="timeline-time">
        <span>{formatTime(currentTime)}</span>
        <span className="timeline-separator">/</span>
        <span>{formatTime(totalDuration)}</span>
      </div>
    </div>
  )
}

export default memo(Timeline)
