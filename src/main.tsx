import React, { useEffect, useMemo, useRef, useState } from 'react'
import ReactDOM from 'react-dom/client'
import { invoke } from '@tauri-apps/api/core'
import {
  Activity,
  Ban,
  Blocks,
  Check,
  ChevronRight,
  Circle,
  Clock3,
  Copy,
  Database,
  FileCode2,
  FilePlus2,
  FolderPlus,
  Gamepad2,
  HardDrive,
  LayoutDashboard,
  ListRestart,
  MessageSquareText,
  Play,
  Plug,
  RefreshCcw,
  Save,
  Search,
  Server,
  Settings,
  Shield,
  Square,
  TerminalSquare,
  Trash2,
  Users,
  WandSparkles,
} from 'lucide-react'
import './styles.css'

type ServerProfile = {
  id: string
  name: string
  directory: string
  jarPath: string
  javaPath: string
  minMemory: number
  maxMemory: number
  port: number
  rconPort: number
  serverType: string
  version: string
  autoEula: boolean
  createdAt: string
  running: boolean
  startedAt?: string | null
  pid?: number | null
  memoryKb?: number | null
}

type TaskProfile = {
  id: string
  name: string
  enabled: boolean
  schedule: string
  action: string
  lastRun?: string | null
}

type AppSettings = {
  closeServerOnExit: boolean
  checkUpdateOnStart: boolean
  showLiveMetrics: boolean
  defaultJavaPath: string
}

type Snapshot = {
  servers: ServerProfile[]
  tasks: TaskProfile[]
  settings: AppSettings
}

type LogLine = {
  time: string
  stream: string
  text: string
}

type FileEntry = {
  name: string
  relativePath: string
  kind: 'folder' | 'file'
  size: number
  modified?: string | null
}

type ConfigProperty = {
  key: string
  value: string
  label: string
  group: string
}

type PlayerEntry = {
  name: string
  uuid: string
  listType: string
}

type ExtensionEntry = {
  name: string
  kind: 'plugin' | 'mod'
  relativePath: string
  size: number
  modified?: string | null
}

const fallbackSettings: AppSettings = {
  closeServerOnExit: true,
  checkUpdateOnStart: true,
  showLiveMetrics: true,
  defaultJavaPath: 'java',
}

const mockSnapshot: Snapshot = {
  servers: [
    {
      id: 'preview',
      name: 'Kuma Survival',
      directory: 'C:/KMCS/servers/kuma-survival',
      jarPath: 'C:/KMCS/servers/kuma-survival/server.jar',
      javaPath: 'java',
      minMemory: 512,
      maxMemory: 2048,
      port: 25565,
      rconPort: 25575,
      serverType: 'Paper',
      version: '1.21.11',
      autoEula: true,
      createdAt: '2026-06-07 14:00:00',
      running: false,
      startedAt: null,
      pid: null,
      memoryKb: null,
    },
  ],
  tasks: [
    { id: 'task-1', name: '每日保存', enabled: true, schedule: '每天 03:30', action: 'save-all' },
    { id: 'task-2', name: '整点公告', enabled: true, schedule: '每 60 分钟', action: 'say 欢迎来到酷码工作室服务器' },
  ],
  settings: fallbackSettings,
}

const navItems = [
  { id: 'dashboard', label: '总览', icon: LayoutDashboard },
  { id: 'console', label: '控制台', icon: TerminalSquare },
  { id: 'files', label: '文件', icon: HardDrive },
  { id: 'config', label: '配置', icon: FileCode2 },
  { id: 'players', label: '玩家', icon: Users },
  { id: 'extensions', label: '扩展', icon: Plug },
  { id: 'tasks', label: '任务', icon: Clock3 },
  { id: 'tools', label: '工具箱', icon: WandSparkles },
  { id: 'settings', label: '设置', icon: Settings },
] as const

type ViewId = (typeof navItems)[number]['id']

async function call<T>(command: string, args?: Record<string, unknown>, fallback?: T): Promise<T> {
  try {
    return await invoke<T>(command, args)
  } catch (error) {
    if (fallback !== undefined && !('__TAURI_INTERNALS__' in window)) return fallback
    throw error
  }
}

function App() {
  const [snapshot, setSnapshot] = useState<Snapshot>(mockSnapshot)
  const [activeServerId, setActiveServerId] = useState<string>('preview')
  const [view, setView] = useState<ViewId>('dashboard')
  const [toast, setToast] = useState<string>('')
  const [busy, setBusy] = useState(false)

  const activeServer = snapshot.servers.find((server) => server.id === activeServerId) ?? snapshot.servers[0]

  const refresh = async () => {
    const next = await call<Snapshot>('get_snapshot', undefined, mockSnapshot)
    setSnapshot(next)
    if (!next.servers.find((server) => server.id === activeServerId)) {
      setActiveServerId(next.servers[0]?.id ?? '')
    }
  }

  useEffect(() => {
    refresh().catch((error) => setToast(String(error)))
    const timer = window.setInterval(() => refresh().catch(() => undefined), 2500)
    return () => window.clearInterval(timer)
  }, [])

  const runAction = async (message: string, action: () => Promise<void>) => {
    setBusy(true)
    try {
      await action()
      await refresh()
      setToast(message)
    } catch (error) {
      setToast(String(error))
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="app-shell">
      <div className="background-art" aria-hidden="true">
        <div className="server-rack rack-left" />
        <div className="server-rack rack-right" />
        <div className="wall-logo" />
        <div className="block-field" />
        <div className="lamp lamp-left" />
        <div className="lamp lamp-right" />
      </div>
      <aside className="sidebar">
        <div className="brand">
          <div className="brand-mark">
            <PixelBear />
          </div>
          <div>
            <strong>KMCS</strong>
            <span>Kuma Minecraft Server</span>
          </div>
        </div>

        <div className="server-picker">
          <span>当前服务器</span>
          <select value={activeServer?.id ?? ''} onChange={(event) => setActiveServerId(event.target.value)}>
            {snapshot.servers.map((server) => (
              <option key={server.id} value={server.id}>
                {server.name}
              </option>
            ))}
          </select>
        </div>

        <nav className="nav-list">
          {navItems.map((item) => {
            const Icon = item.icon
            return (
              <button key={item.id} className={view === item.id ? 'active' : ''} onClick={() => setView(item.id)}>
                <Icon size={18} />
                <span>{item.label}</span>
              </button>
            )
          })}
        </nav>

        <div className="studio-panel">
          <span>酷码工作室</span>
          <strong>本地桌面运维核心</strong>
          <small>Rust 进程管理 · React 控制台 · Tauri 桌面交付</small>
        </div>
      </aside>

      <main className="workspace">
        <header className="topbar">
          <div>
            <span className="eyebrow">Kuma Studio / Server Ops</span>
            <h1>{titleFor(view)}</h1>
          </div>
          <div className="top-actions">
            <button className="icon-button" onClick={refresh} title="刷新">
              <RefreshCcw size={18} />
            </button>
            {activeServer && (
              <StatusPill running={activeServer.running} label={activeServer.running ? '运行中' : '已停止'} />
            )}
          </div>
        </header>

        {activeServer || view === 'settings' ? (
          <div className="content">
            {activeServer && view === 'dashboard' && (
              <Dashboard
                server={activeServer}
                servers={snapshot.servers}
                busy={busy}
                onCreate={() => setView('settings')}
                onStart={() => runAction('服务器启动命令已发送', () => call('start_server', { serverId: activeServer.id }))}
                onStop={() => runAction('服务器停止命令已发送', () => call('stop_server', { serverId: activeServer.id }))}
                onAcceptEula={() => runAction('EULA 已写入', () => call('accept_eula', { serverId: activeServer.id }))}
              />
            )}
            {activeServer && view === 'console' && <ConsoleView server={activeServer} />}
            {activeServer && view === 'files' && <FilesView server={activeServer} />}
            {activeServer && view === 'config' && <ConfigView server={activeServer} />}
            {activeServer && view === 'players' && <PlayersView server={activeServer} />}
            {activeServer && view === 'extensions' && <ExtensionsView server={activeServer} />}
            {activeServer && view === 'tasks' && <TasksView tasks={snapshot.tasks} server={activeServer} onSaved={refresh} />}
            {activeServer && view === 'tools' && <ToolsView server={activeServer} />}
            {view === 'settings' && (
              <SettingsView
                settings={snapshot.settings}
                onSaved={refresh}
                onImported={async () => {
                  await refresh()
                  setView('dashboard')
                }}
              />
            )}
          </div>
        ) : (
          <EmptyState onCreate={() => setView('settings')} />
        )}
      </main>

      {toast && (
        <div className="toast" onAnimationEnd={() => setToast('')}>
          <Check size={16} />
          {toast}
        </div>
      )}
    </div>
  )
}

function PixelBear() {
  return (
    <div className="pixel-bear" aria-hidden="true">
      <i className="bear-ear left" />
      <i className="bear-ear right" />
      <i className="bear-head" />
      <i className="bear-face" />
      <i className="bear-eye left" />
      <i className="bear-eye right" />
      <i className="bear-nose" />
    </div>
  )
}

function titleFor(view: ViewId) {
  return (
    {
      dashboard: '服务器总览',
      console: '实时控制台',
      files: '文件管理',
      config: '配置中心',
      players: '玩家管理',
      extensions: 'MOD 与插件',
      tasks: '计划任务',
      tools: '工具箱',
      settings: '系统设置',
    } satisfies Record<ViewId, string>
  )[view]
}

function StatusPill({ running, label }: { running: boolean; label: string }) {
  return (
    <span className={running ? 'status-pill running' : 'status-pill'}>
      <Circle size={10} fill="currentColor" />
      {label}
    </span>
  )
}

function Dashboard({
  server,
  servers,
  busy,
  onCreate,
  onStart,
  onStop,
  onAcceptEula,
}: {
  server: ServerProfile
  servers: ServerProfile[]
  busy: boolean
  onCreate: () => void
  onStart: () => void
  onStop: () => void
  onAcceptEula: () => void
}) {
  return (
    <div className="dashboard-grid">
      <section className="hero-panel">
        <div className="hero-copy">
          <span className="eyebrow">KMCS 服务器核心</span>
          <h2>{server.name}</h2>
          <p>{server.serverType} · {server.version} · {server.directory}</p>
          <div className="hero-actions">
            <button className="primary" disabled={busy || server.running} onClick={onStart}>
              <Play size={17} />
              启动
            </button>
            <button className="danger" disabled={busy || !server.running} onClick={onStop}>
              <Square size={15} />
              停止
            </button>
            <button onClick={onAcceptEula}>
              <Shield size={17} />
              接受 EULA
            </button>
            <button onClick={onCreate}>
              <Server size={17} />
              新建/导入
            </button>
          </div>
        </div>
        <div className="voxel-scene" aria-hidden="true">
          {Array.from({ length: 42 }).map((_, index) => (
            <i key={index} style={{ '--i': index } as React.CSSProperties} />
          ))}
        </div>
      </section>

      <Metric title="进程" value={server.pid ? String(server.pid) : '-'} detail={server.running ? '本地服务进程' : '未运行'} icon={Activity} tone="green" />
      <Metric title="内存" value={server.memoryKb ? `${(server.memoryKb / 1024).toFixed(1)} MB` : `${server.minMemory}M / ${server.maxMemory}M`} detail="真实进程内存 / JVM 参数" icon={Database} tone="blue" />
      <Metric title="端口" value={String(server.port)} detail={`RCON ${server.rconPort}`} icon={Plug} tone="red" />
      <Metric title="服务器数" value={String(servers.length)} detail="KMCS 已登记实例" icon={Blocks} tone="violet" />

      <section className="panel wide">
        <div className="panel-title">
          <h3>运行信息</h3>
          <StatusPill running={server.running} label={server.running ? '服务在线' : '服务离线'} />
        </div>
        <div className="info-table">
          <Info label="服务端目录" value={server.directory} />
          <Info label="核心文件" value={server.jarPath} />
          <Info label="Java 路径" value={server.javaPath} />
          <Info label="创建时间" value={server.createdAt} />
          <Info label="启动时间" value={server.startedAt ?? '未运行'} />
          <Info label="进程 PID" value={server.pid ? String(server.pid) : '未运行'} />
          <Info label="服务器 ID" value={server.id} />
        </div>
      </section>
    </div>
  )
}

function Metric({ title, value, detail, icon: Icon, tone }: { title: string; value: string; detail: string; icon: typeof Activity; tone: string }) {
  return (
    <section className={`metric tone-${tone}`}>
      <Icon size={20} />
      <span>{title}</span>
      <strong>{value}</strong>
      <small>{detail}</small>
    </section>
  )
}

function Info({ label, value }: { label: string; value: string }) {
  return (
    <div>
      <span>{label}</span>
      <button title="复制" onClick={() => navigator.clipboard?.writeText(value)}>
        <code>{value}</code>
        <Copy size={14} />
      </button>
    </div>
  )
}

function ConsoleView({ server }: { server: ServerProfile }) {
  const [logs, setLogs] = useState<LogLine[]>([])
  const [command, setCommand] = useState('list')
  const endRef = useRef<HTMLDivElement>(null)

  const refreshLogs = async () => {
    const preview: LogLine[] = [
      { time: '14:00:00', stream: 'kmcs', text: '控制台已准备，可以启动服务器后查看实时日志。' },
    ]
    const nextLogs = await call('get_logs', { serverId: server.id }, preview)
    setLogs(nextLogs.slice(-10))
  }

  useEffect(() => {
    refreshLogs()
    const timer = window.setInterval(refreshLogs, 1200)
    return () => window.clearInterval(timer)
  }, [server.id])

  useEffect(() => {
    endRef.current?.scrollIntoView({ behavior: 'smooth' })
  }, [logs])

  const send = async () => {
    if (!command.trim()) return
    await call('send_command', { serverId: server.id, command })
    setCommand('')
    await refreshLogs()
  }

  return (
    <section className="panel full-height">
      <div className="panel-title">
        <h3>控制台</h3>
        <div className="quick-row">
          {['list', 'save-all', 'time query daytime', 'say KMCS 控制台消息'].map((item) => (
            <button key={item} onClick={() => setCommand(item)}>
              {item}
            </button>
          ))}
        </div>
      </div>
      <div className="terminal">
        {logs.length === 0 ? (
          <p className="muted">服务器启动后，日志会实时显示在这里。</p>
        ) : (
          logs.map((line, index) => (
            <div key={`${line.time}-${index}`} className={`log-line ${line.stream}`}>
              <span>{line.time}</span>
              <b>{line.stream}</b>
              <p>{line.text}</p>
            </div>
          ))
        )}
        <div ref={endRef} />
      </div>
      <div className="command-bar">
        <TerminalSquare size={18} />
        <input value={command} onChange={(event) => setCommand(event.target.value)} onKeyDown={(event) => event.key === 'Enter' && send()} placeholder="输入 Minecraft 服务端命令" />
        <button className="primary" onClick={send}>发送</button>
      </div>
    </section>
  )
}

function FilesView({ server }: { server: ServerProfile }) {
  const [path, setPath] = useState('')
  const [entries, setEntries] = useState<FileEntry[]>([])
  const [selected, setSelected] = useState<FileEntry | null>(null)
  const [content, setContent] = useState('')
  const [query, setQuery] = useState('')

  const load = async (nextPath = path) => {
    const fallback: FileEntry[] = [
      { name: 'server.properties', relativePath: 'server.properties', kind: 'file', size: 248, modified: null },
      { name: 'logs', relativePath: 'logs', kind: 'folder', size: 0, modified: null },
      { name: 'plugins', relativePath: 'plugins', kind: 'folder', size: 0, modified: null },
    ]
    setEntries(await call('list_files', { serverId: server.id, relativePath: nextPath }, fallback))
    setPath(nextPath)
  }

  useEffect(() => {
    load('')
  }, [server.id])

  const openEntry = async (entry: FileEntry) => {
    if (entry.kind === 'folder') {
      await load(entry.relativePath)
      setSelected(null)
      setContent('')
      return
    }
    setSelected(entry)
    setContent(await call('read_file', { serverId: server.id, relativePath: entry.relativePath }, '# 预览模式\n'))
  }

  const deleteSelected = async () => {
    if (!selected) return
    await call('delete_file_entry', { serverId: server.id, relativePath: selected.relativePath })
    setSelected(null)
    setContent('')
    await load()
  }

  const filtered = entries.filter((entry) => entry.name.toLowerCase().includes(query.toLowerCase()))
  const parentPath = path.split('/').slice(0, -1).join('/')

  return (
    <div className="split-view">
      <section className="panel">
        <div className="panel-title">
          <h3>文件浏览</h3>
          <div className="icon-row">
            <button className="icon-button" title="刷新" onClick={() => load()}>
              <RefreshCcw size={17} />
            </button>
            <button className="icon-button" title="新建文件" onClick={() => call('create_file_entry', { serverId: server.id, relativePath: `${path ? `${path}/` : ''}new-file.txt`, kind: 'file' }).then(() => load())}>
              <FilePlus2 size={17} />
            </button>
            <button className="icon-button" title="新建文件夹" onClick={() => call('create_file_entry', { serverId: server.id, relativePath: `${path ? `${path}/` : ''}new-folder`, kind: 'folder' }).then(() => load())}>
              <FolderPlus size={17} />
            </button>
          </div>
        </div>
        <div className="searchbox">
          <Search size={16} />
          <input value={query} onChange={(event) => setQuery(event.target.value)} placeholder="搜索当前目录" />
        </div>
        <div className="pathbar">
          <button onClick={() => load('')}>根目录</button>
          {path && <button onClick={() => load(parentPath)}>上一级</button>}
          <span>{path || '/'}</span>
        </div>
        <div className="file-list">
          {filtered.map((entry) => (
            <button key={entry.relativePath} onClick={() => openEntry(entry)}>
              {entry.kind === 'folder' ? <HardDrive size={17} /> : <FileCode2 size={17} />}
              <span>{entry.name}</span>
              <small>{entry.kind === 'folder' ? '文件夹' : formatSize(entry.size)}</small>
              <ChevronRight size={16} />
            </button>
          ))}
        </div>
      </section>
      <section className="panel editor-panel">
        <div className="panel-title">
          <h3>{selected?.name ?? '文件预览'}</h3>
          <button className="primary" disabled={!selected} onClick={() => selected && call('write_file', { serverId: server.id, relativePath: selected.relativePath, content })}>
            <Save size={16} />
            保存
          </button>
          <button className="danger" disabled={!selected} onClick={deleteSelected}>
            <Trash2 size={16} />
            删除
          </button>
        </div>
        <textarea value={content} onChange={(event) => setContent(event.target.value)} placeholder="选择一个文本文件进行编辑" />
      </section>
    </div>
  )
}

function ConfigView({ server }: { server: ServerProfile }) {
  const [properties, setProperties] = useState<ConfigProperty[]>([])
  const [group, setGroup] = useState('全部')

  const load = async () => {
    setProperties(await call('read_server_properties', { serverId: server.id }, [
      { key: 'motd', value: 'KMCS Powered Server', label: '服务器 MOTD', group: '基础' },
      { key: 'difficulty', value: 'easy', label: '游戏难度', group: '玩法' },
      { key: 'max-players', value: '20', label: '最大玩家数', group: '基础' },
    ]))
  }

  useEffect(() => {
    load()
  }, [server.id])

  const groups = ['全部', ...Array.from(new Set(properties.map((item) => item.group)))]
  const shown = group === '全部' ? properties : properties.filter((item) => item.group === group)

  const update = (key: string, value: string) => {
    setProperties((items) => items.map((item) => (item.key === key ? { ...item, value } : item)))
  }

  return (
    <section className="panel">
      <div className="panel-title">
        <h3>server.properties</h3>
        <div className="quick-row">
          {groups.map((item) => (
            <button key={item} className={group === item ? 'selected' : ''} onClick={() => setGroup(item)}>
              {item}
            </button>
          ))}
          <button className="primary" onClick={() => call('write_server_properties', { serverId: server.id, properties })}>
            <Save size={16} />
            保存配置
          </button>
        </div>
      </div>
      <div className="config-grid">
        {shown.map((property) => (
          <label key={property.key}>
            <span>{property.label}</span>
            <small>{property.key}</small>
            <input value={property.value} onChange={(event) => update(property.key, event.target.value)} />
          </label>
        ))}
      </div>
    </section>
  )
}

function PlayersView({ server }: { server: ServerProfile }) {
  const [name, setName] = useState('')
  const [preset, setPreset] = useState('list')
  const [listType, setListType] = useState<'whitelist' | 'ops' | 'banned'>('whitelist')
  const [players, setPlayers] = useState<PlayerEntry[]>([])
  const command = useMemo(() => preset.replace('{player}', name || 'Steve'), [preset, name])

  const loadPlayers = async () => {
    setPlayers(await call('list_player_entries', { serverId: server.id, listType }, []))
  }

  useEffect(() => {
    loadPlayers()
  }, [server.id, listType])

  const addPlayer = async () => {
    await call('add_player_entry', { serverId: server.id, listType, name })
    await loadPlayers()
  }

  const removePlayer = async (playerName: string) => {
    await call('remove_player_entry', { serverId: server.id, listType, name: playerName })
    await loadPlayers()
  }

  return (
    <div className="players-grid">
      <section className="panel">
        <div className="panel-title">
          <h3>玩家名单</h3>
          <div className="quick-row">
            {[
              ['whitelist', '白名单'],
              ['ops', 'OP'],
              ['banned', '封禁'],
            ].map(([key, label]) => (
              <button key={key} className={listType === key ? 'selected' : ''} onClick={() => setListType(key as typeof listType)}>
                {label}
              </button>
            ))}
          </div>
        </div>
        <div className="player-list">
          {players.length === 0 ? (
            <div className="empty-list">
              <Users size={42} />
              <strong>当前列表为空</strong>
              <span>添加玩家后会写入对应的 Minecraft JSON 文件。</span>
            </div>
          ) : (
            players.map((player) => (
              <article key={`${player.listType}-${player.name}`}>
                <div>
                  <strong>{player.name}</strong>
                  <small>{player.uuid || '无 UUID'}</small>
                </div>
                <button className="icon-button" title="移除" onClick={() => removePlayer(player.name)}>
                  <Trash2 size={16} />
                </button>
              </article>
            ))
          )}
        </div>
      </section>
      <section className="panel">
        <div className="panel-title">
          <h3>玩家操作</h3>
          <StatusPill running={server.running} label={server.running ? '可发送命令' : '离线'} />
        </div>
        <div className="form-grid">
          <label>
            玩家名
            <input value={name} onChange={(event) => setName(event.target.value)} placeholder="Steve" />
          </label>
          <label>
            操作
            <select value={preset} onChange={(event) => setPreset(event.target.value)}>
              <option value="list">查看在线玩家</option>
              <option value="whitelist add {player}">添加白名单</option>
              <option value="op {player}">授予 OP</option>
              <option value="deop {player}">移除 OP</option>
              <option value="kick {player}">踢出玩家</option>
              <option value="ban {player}">封禁玩家</option>
            </select>
          </label>
        </div>
        <div className="command-preview">{command}</div>
        <div className="quick-row">
          <button onClick={addPlayer}>
            <Users size={16} />
            写入名单
          </button>
          <button onClick={loadPlayers}>
            <RefreshCcw size={16} />
            刷新名单
          </button>
        </div>
        <button className="primary" onClick={() => call('send_command', { serverId: server.id, command })}>
          <Gamepad2 size={16} />
          执行玩家命令
        </button>
      </section>
    </div>
  )
}

function ExtensionsView({ server }: { server: ServerProfile }) {
  const [kind, setKind] = useState<'plugin' | 'mod'>('plugin')
  const [items, setItems] = useState<ExtensionEntry[]>([])
  const [sourcePath, setSourcePath] = useState('')

  const load = async () => {
    setItems(await call('list_extensions', { serverId: server.id, kind }, []))
  }

  useEffect(() => {
    load()
  }, [server.id, kind])

  const install = async () => {
    await call('install_extension_file', { serverId: server.id, kind, sourcePath })
    setSourcePath('')
    await load()
  }

  const remove = async (relativePath: string) => {
    await call('remove_extension_file', { serverId: server.id, relativePath })
    await load()
  }

  return (
    <section className="panel">
      <div className="panel-title">
        <h3>MOD 与插件</h3>
        <div className="quick-row">
          <button className={kind === 'plugin' ? 'selected' : ''} onClick={() => setKind('plugin')}>插件</button>
          <button className={kind === 'mod' ? 'selected' : ''} onClick={() => setKind('mod')}>MOD</button>
          <button onClick={load}>
            <RefreshCcw size={16} />
            刷新
          </button>
        </div>
      </div>
      <div className="install-row">
        <input value={sourcePath} onChange={(event) => setSourcePath(event.target.value)} placeholder="输入本地 .jar 文件路径，例如 C:\\Downloads\\LuckPerms.jar" />
        <button className="primary" onClick={install}>
          <Plug size={16} />
          安装到 {kind === 'plugin' ? 'plugins' : 'mods'}
        </button>
      </div>
      <div className="extension-grid">
        {items.length === 0 ? (
          <div className="drop-zone">
            <Blocks size={28} />
            <strong>{kind === 'plugin' ? 'plugins' : 'mods'} 目录为空</strong>
            <span>输入 jar 文件路径后安装，KMCS 会复制到服务端扩展目录。</span>
          </div>
        ) : (
          items.map((item) => (
            <article key={item.relativePath} className="extension-item">
              <Plug size={22} />
              <strong>{item.name}</strong>
              <span>{item.kind === 'plugin' ? '插件' : 'MOD'}</span>
              <small>{formatSize(item.size)} · {item.modified ?? '未知时间'}</small>
              <button className="danger" onClick={() => remove(item.relativePath)}>
                <Trash2 size={16} />
                删除
              </button>
            </article>
          ))
        )}
      </div>
      <div className="drop-zone">
        <Blocks size={28} />
        <strong>扩展目录</strong>
        <span>插件放入 plugins，MOD 放入 mods。KMCS 会统一展示、刷新和排队处理。</span>
      </div>
    </section>
  )
}

function TasksView({ tasks, server, onSaved }: { tasks: TaskProfile[]; server: ServerProfile; onSaved: () => void }) {
  const [items, setItems] = useState<TaskProfile[]>(tasks)
  useEffect(() => setItems(tasks), [tasks])

  const add = () => {
    setItems((current) => [
      ...current,
      { id: crypto.randomUUID(), name: '新计划任务', enabled: true, schedule: '每 30 分钟', action: 'say KMCS 自动任务', lastRun: null },
    ])
  }

  const update = (id: string, patch: Partial<TaskProfile>) => {
    setItems((current) => current.map((item) => (item.id === id ? { ...item, ...patch } : item)))
  }

  const save = async () => {
    await call('save_tasks', { tasks: items })
    onSaved()
  }

  const run = async (taskId: string) => {
    await call('run_task', { serverId: server.id, taskId })
    onSaved()
  }

  return (
    <section className="panel">
      <div className="panel-title">
        <h3>计划任务</h3>
        <div className="quick-row">
          <button onClick={add}>
            <Clock3 size={16} />
            新建任务
          </button>
          <button className="primary" onClick={save}>
            <Save size={16} />
            保存任务
          </button>
        </div>
      </div>
      <div className="task-list">
        {items.map((task) => (
          <article key={task.id}>
            <label className="toggle-line">
              <input type="checkbox" checked={task.enabled} onChange={(event) => update(task.id, { enabled: event.target.checked })} />
              启用
            </label>
            <input value={task.name} onChange={(event) => update(task.id, { name: event.target.value })} />
            <input value={task.schedule} onChange={(event) => update(task.id, { schedule: event.target.value })} />
            <input value={task.action} onChange={(event) => update(task.id, { action: event.target.value })} />
            <button className="icon-button" title="立即执行" onClick={() => run(task.id)}>
              <Play size={16} />
            </button>
            <button className="icon-button" title="删除" onClick={() => setItems((current) => current.filter((item) => item.id !== task.id))}>
              <Trash2 size={17} />
            </button>
          </article>
        ))}
      </div>
    </section>
  )
}

function ToolsView({ server }: { server: ServerProfile }) {
  const [motd, setMotd] = useState('§b§lKMCS §f酷码工作室服务器')
  const [tellraw, setTellraw] = useState('欢迎来到酷码工作室服务器')
  const tellrawCommand = `/tellraw @a {"text":"${tellraw.replaceAll('"', '\\"')}","color":"aqua","bold":true}`

  return (
    <div className="tools-grid">
      <section className="panel">
        <div className="panel-title">
          <h3>MOTD 编辑器</h3>
          <div className="quick-row">
            <button onClick={() => navigator.clipboard?.writeText(motd)}>
              <Copy size={16} />
              复制
            </button>
            <button className="primary" onClick={() => call('apply_motd', { serverId: server.id, motd })}>
              <Save size={16} />
              应用到服务器
            </button>
          </div>
        </div>
        <div className="motd-preview">
          <span>{motd.replace(/§[0-9a-fklmnor]/gi, '')}</span>
          <small>{server.name} · {server.version}</small>
        </div>
        <textarea value={motd} onChange={(event) => setMotd(event.target.value)} />
        <div className="color-row">
          {'0123456789abcdef'.split('').map((color) => (
            <button key={color} onClick={() => setMotd((value) => `${value}§${color}`)}>
              §{color}
            </button>
          ))}
        </div>
      </section>
      <section className="panel">
        <div className="panel-title">
          <h3>Tellraw 生成器</h3>
          <div className="quick-row">
            <button onClick={() => navigator.clipboard?.writeText(tellrawCommand)}>
              <Copy size={16} />
              复制命令
            </button>
            <button className="primary" onClick={() => call('send_command', { serverId: server.id, command: tellrawCommand.replace(/^\//, '') })}>
              <MessageSquareText size={16} />
              发送
            </button>
          </div>
        </div>
        <textarea value={tellraw} onChange={(event) => setTellraw(event.target.value)} />
        <pre className="command-preview">{tellrawCommand}</pre>
      </section>
    </div>
  )
}

function SettingsView({ settings, onSaved, onImported }: { settings: AppSettings; onSaved: () => void; onImported: () => void }) {
  const [local, setLocal] = useState(settings)
  const [serverForm, setServerForm] = useState({
    name: 'Kuma Survival',
    directory: 'C:\\KMCS\\servers\\kuma-survival',
    jarPath: '',
    javaPath: 'java',
    minMemory: 512,
    maxMemory: 2048,
    port: 25565,
    rconPort: 25575,
    serverType: 'Vanilla',
    version: '1.21.11',
    autoEula: true,
  })
  const [importDir, setImportDir] = useState('C:\\Users\\Kioxia\\Desktop\\snowolf_test_server\\server-xzVcA')

  const saveSettings = async () => {
    await call('save_settings', { settings: local })
    onSaved()
  }

  const createServer = async () => {
    await call('create_server', { request: serverForm })
    onImported()
  }

  const importServer = async () => {
    await call('import_server', { directory: importDir, name: undefined })
    onImported()
  }

  return (
    <div className="settings-grid">
      <section className="panel">
        <div className="panel-title">
          <h3>新建服务器</h3>
          <button className="primary" onClick={createServer}>
            <Server size={16} />
            创建
          </button>
        </div>
        <div className="form-grid">
          <Field label="服务器名称" value={serverForm.name} onChange={(value) => setServerForm({ ...serverForm, name: value })} />
          <Field label="服务器目录" value={serverForm.directory} onChange={(value) => setServerForm({ ...serverForm, directory: value })} />
          <Field label="核心 jar 路径" value={serverForm.jarPath} onChange={(value) => setServerForm({ ...serverForm, jarPath: value })} />
          <Field label="Java 路径" value={serverForm.javaPath} onChange={(value) => setServerForm({ ...serverForm, javaPath: value })} />
          <Field label="类型" value={serverForm.serverType} onChange={(value) => setServerForm({ ...serverForm, serverType: value })} />
          <Field label="版本" value={serverForm.version} onChange={(value) => setServerForm({ ...serverForm, version: value })} />
          <Field label="最小内存 M" value={String(serverForm.minMemory)} onChange={(value) => setServerForm({ ...serverForm, minMemory: Number(value) || 512 })} />
          <Field label="最大内存 M" value={String(serverForm.maxMemory)} onChange={(value) => setServerForm({ ...serverForm, maxMemory: Number(value) || 2048 })} />
          <Field label="游戏端口" value={String(serverForm.port)} onChange={(value) => setServerForm({ ...serverForm, port: Number(value) || 25565 })} />
          <Field label="RCON 端口" value={String(serverForm.rconPort)} onChange={(value) => setServerForm({ ...serverForm, rconPort: Number(value) || 25575 })} />
        </div>
        <label className="toggle-line">
          <input type="checkbox" checked={serverForm.autoEula} onChange={(event) => setServerForm({ ...serverForm, autoEula: event.target.checked })} />
          创建时自动写入 EULA
        </label>
        <p className="hint">核心 jar 路径留空时，Vanilla / Auto / Official 类型会自动下载 Mojang 官方 server.jar；版本可填写具体版本或 latest。</p>
      </section>

      <section className="panel">
        <div className="panel-title">
          <h3>导入已有服务器</h3>
          <button onClick={importServer}>
            <Database size={16} />
            导入
          </button>
        </div>
        <Field label="已有服务器目录" value={importDir} onChange={setImportDir} />
        <p className="hint">可以直接导入已经存在 server.jar、server.properties、world 的服务端目录。</p>
      </section>

      <section className="panel">
        <div className="panel-title">
          <h3>通用设置</h3>
          <button className="primary" onClick={saveSettings}>
            <Save size={16} />
            保存
          </button>
        </div>
        <div className="switch-list">
          <Switch label="退出 KMCS 时关闭服务器" value={local.closeServerOnExit} onChange={(value) => setLocal({ ...local, closeServerOnExit: value })} />
          <Switch label="启动时检查更新" value={local.checkUpdateOnStart} onChange={(value) => setLocal({ ...local, checkUpdateOnStart: value })} />
          <Switch label="显示实时指标" value={local.showLiveMetrics} onChange={(value) => setLocal({ ...local, showLiveMetrics: value })} />
        </div>
        <Field label="默认 Java 路径" value={local.defaultJavaPath} onChange={(value) => setLocal({ ...local, defaultJavaPath: value })} />
      </section>
    </div>
  )
}

function Field({ label, value, onChange }: { label: string; value: string; onChange: (value: string) => void }) {
  return (
    <label>
      {label}
      <input value={value} onChange={(event) => onChange(event.target.value)} />
    </label>
  )
}

function Switch({ label, value, onChange }: { label: string; value: boolean; onChange: (value: boolean) => void }) {
  return (
    <label className="switch">
      <span>{label}</span>
      <input type="checkbox" checked={value} onChange={(event) => onChange(event.target.checked)} />
    </label>
  )
}

function EmptyState({ onCreate }: { onCreate: () => void }) {
  return (
    <section className="empty-app">
      <Server size={52} />
      <h2>还没有服务器</h2>
      <p>先创建或导入一个 Minecraft 服务端，KMCS 会接管启动、日志、文件、配置和任务。</p>
      <button className="primary" onClick={onCreate}>
        <Server size={17} />
        创建/导入服务器
      </button>
    </section>
  )
}

function formatSize(size: number) {
  if (size < 1024) return `${size} B`
  if (size < 1024 * 1024) return `${(size / 1024).toFixed(1)} KB`
  return `${(size / 1024 / 1024).toFixed(1)} MB`
}

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
)
