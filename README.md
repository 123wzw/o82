# Raft Consensus Visualizer

一个用于教学和研究Raft共识算法的交互式3D可视化工具。

## 项目概述

该项目实现了Raft共识算法的核心功能，并通过3D可视化方式展示：

- **Rust后端**: 实现Raft核心算法（Leader选举、日志复制、状态机转换）和WebSocket服务
- **React前端**: 使用Three.js构建3D可视化场景，实时展示集群状态

## 项目结构

```
.
├── raft-visualizer-backend/     # Rust后端
│   ├── src/
│   │   ├── main.rs              # 程序入口
│   │   ├── websocket.rs         # WebSocket服务
│   │   └── raft/                # Raft核心模块
│   │       ├── mod.rs
│   │       ├── types.rs         # 类型定义
│   │       ├── node.rs          # Raft节点实现
│   │       └── cluster.rs       # 集群管理
│   └── Cargo.toml
│
└── raft-visualizer-frontend/    # React前端
    ├── src/
    │   ├── App.jsx              # 主应用
    │   ├── main.jsx             # 入口
    │   ├── index.css            # 样式
    │   └── components/          # 3D组件
    │       ├── Scene.jsx        # 3D场景
    │       ├── ServerNode.jsx   # 服务器节点模型
    │       ├── LogParticles.jsx # 日志粒子
    │       └── ConnectionLines.jsx # 连接线
    └── package.json
```

## Raft核心功能

### 1. Leader选举
- 节点状态：Follower → Candidate → Leader
- 随机选举超时机制（150-300ms）
- 多数投票原则
- 任期（Term）单调递增

### 2. 日志复制
- Leader接收客户端请求
- 日志并行复制到Follower
- 多数提交后应用到状态机
- 日志一致性检查

### 3. 状态机转换
- 每个节点维护独立状态机
- 心跳机制维持Leader权威
- 处理过时请求（任期检查）

## 快速开始

### 后端启动

```bash
cd raft-visualizer-backend
cargo build
cargo run
```

后端服务将在 `http://localhost:8080` 启动

### 前端启动

```bash
cd raft-visualizer-frontend
npm install
npm run dev
```

前端应用将在 `http://localhost:3000` 启动

## 3D可视化说明

### 节点颜色
- 🟡 **黄色**: Leader节点（有皇冠指示）
- 🟠 **橙色**: Candidate节点（有旋转粒子）
- 🟢 **绿色**: Follower节点

### 视觉元素
- **发光光环**: 表示节点当前的活跃状态
- **流动粒子**: 表示日志条目在节点间传输
- **连接线**: 黄色为Leader连接，紫色为普通连接
- **状态面板**: 实时显示每个节点的Term、日志数、提交索引

### 交互控制
- 鼠标拖拽: 旋转视角
- 滚轮: 缩放
- 右键拖拽: 平移

## API接口

### WebSocket事件

服务端推送的事件类型：

| 事件类型 | 说明 |
|---------|------|
| `state_changed` | 节点角色状态变更 |
| `log_appended` | 新日志条目追加 |
| `leader_elected` | 新Leader选举成功 |
| `heartbeat` | Leader心跳 |
| `vote_requested` | 请求投票 |
| `vote_granted` | 投票授予 |
| `commit_updated` | 提交索引更新 |

### HTTP接口

- `GET /api/state` - 获取集群状态
- `POST /api/command` - 发送命令
  ```json
  { "command": "your_command" }
  ```
- `POST /api/add-node` - 添加新节点

## 技术栈

### 后端
- **Rust**: 高性能系统编程语言
- **Tokio**: 异步运行时
- **Warp**: Web框架 + WebSocket支持
- **Serde**: 序列化/反序列化
- **Uuid**: 唯一标识

### 前端
- **React 18**: UI框架
- **Three.js**: 3D图形库
- **@react-three/fiber**: React Three.js渲染器
- **@react-three/drei**: 实用组件库
- **Vite**: 构建工具

## 学习资源

- [Raft官方网站](https://raft.github.io/)
- [Raft论文](https://raft.github.io/raft.pdf)
- [The Secret Lives of Data - Raft](https://thesecretlivesofdata.com/raft/)

## 许可证

MIT
