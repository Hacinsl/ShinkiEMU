# ShinkiEMU 全新 v4 实验分支

本分支使用独立的 Manager、CoreKit 和生产者仓库。正式版 v3 与早期实验版的核心需要重新构建。请使用单独的数据目录测试，保留原游戏和存档。

## 本地构建

在同一父目录准备 CoreKit、Lucifen、RoukakuEngine、CrySirror、NP2kai 和 PPSSPP 的配套实验分支。Manager 可以位于另一目录。开发时使用本地源码，避免在协议调整期间发布临时依赖版本。

从 Manager 根目录运行以下命令。将第一行改为实际的配套仓库父目录。已有链接时核对它的目标。

~~~powershell
$repos = (Resolve-Path ..).Path
New-Item -ItemType Directory -Force -Path .work
New-Item -ItemType Junction -Path .work/CoreKit-v4 -Target "$repos/CoreKit"
cargo build --locked -p shinki-emu-manager -p shinki-emu-headless
cargo build --locked --manifest-path "$repos/Lucifen/Cargo.toml" -p shinki-emu-core-shinki-emu-lucifen
cargo +stable build --locked --release --manifest-path "$repos/CrySirror/Cargo.toml" -p crysirror-shinkiemu
~~~

非 Windows 系统用目录符号链接替代 Junction。NP2kai 和 PPSSPP 的构建命令分别在生产者的 shinki/README.md。PPSSPP 需要匹配的系统资源。保持 CoreKit 生成头文件与 Rust ABI 一致。不要把测试路径或临时依赖写入正式发布配置。

## 加载与扩展

1. Manager 从已校验的包读取目标、家族和实现 ID。已知家族按元数据发现。多实现模块在静态目录中声明逻辑 ID 和各自的函数表。
2. 宿主查询模块并检查布局标识。按选中的实现绑定支持的扩展，调用一次 open。额外探测是可选操作。所选核心在打开时完成最终内容校验。
3. 会话操作包括 open、input、state、cancel、close。描述和扩展发现属于模块接口。可选服务包括软件帧、控制、音频、字幕、GPU 场景、资源超分和回调。详见 CoreKit 仓库的 ABI-v4.md 和生成头文件。
4. 关闭时撤销未完成的调用并释放会话。帧租约由消费者在真正用完后归还。扩展作者不持有宿主对象或跨 Worker 的指针。

## Luau 扩展

只启用信任的来源。启用后可使用核心公开的回调。脚本可返回带有 on_open 的表，桌面文本扩展也可返回 on_text 或原有的变换函数。下面的示例使用 Lucifen 的可用性判断。正常的 false 是有效数据。

~~~lua
return {
    on_open = function(config)
        if core.can_save then
            local available = core.can_save()
            assert(type(available) == "boolean")
        end
    end,
    on_text = function(item, config)
        return item.text
    end,
}
~~~

core.open_save_menu() 只请求打开原生选槽界面。核心检查当前位置能否执行。等待嵌套调用期间只开放无副作用的回调。状态发生变化后以核心执行时的判断为准。回调收到成功状态不代表完成了存档写入。

初次安装默认关闭。更新保留已启用或停用状态，启用和更新在下一次会话生效。禁用使已有激活代次失效，不能撤销已经执行的动作。脚本资源仅开放包内有界 UTF-8 数据。文件补丁另有独立的事务与恢复日志。

~~~powershell
shinki-emu-manager extension-install demo ./demo.luau
shinki-emu-manager extension-install demo ./demo.zip
shinki-emu-manager extension-fetch demo https://example.org/extensions/catalog.json
shinki-emu-manager extension-from-core demo ./installed/core
shinki-emu-manager extension-enable demo true
shinki-emu-manager extension-list
~~~

ZIP 根目录的 extension.json 使用下列格式，脚本通过 resources["names.json"] 读取附带的文本资源。

~~~json
{"api":1,"id":"demo","entry":"main.luau"}
~~~

在线目录采用以下结构。示例域名与摘要为占位值，实际文件使用 64 位十六进制 SHA-256。资源位于同一 HTTPS 来源。

~~~json
{"schema":"shinki.emu.extensions.v1","entries":[{"id":"demo","url":"demo.zip","sha256":"<sha256>"}]}
~~~

随核心分发的包要在受校验文件表内放置 extensions/demo.zip。Web 生产者还需在 web.json 的 extensions 数组列出 demo。在 Web 的 Luau 对话框导入或安装后单独勾选启用。Web 首轮支持会话启动回调。桌面文本脚本的全部处理阶段尚未在浏览器验证。

## 平台与验证

Windows 使用 Manager 的 headless 子命令，从隔离副本运行游戏。静态 Web 使用 Platforms/Web/web.py 构建，并在本地 HTTP 站点测试。桌面和网页复用 Manager 域逻辑，Web 适配浏览器读写、Worker、音频和呈现。Lucifen 与 NP2kai 共用 CoreKit 的 Emscripten 会话适配。运行说明见 [Web 构建指南](../../Platforms/Web/README.md)。

软件帧、宿主 GPU 和可选资源超分按能力使用。PPSSPP 首轮仅使用软件渲染。CrySirror 的逻辑实现目录验证与实际游戏覆盖分别记录。完整发布需要重新固定依赖、验证正式包、目标矩阵与真实游戏，实验构建不作为发布凭证。
