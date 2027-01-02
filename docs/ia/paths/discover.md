<!-- 生成文件，不要手改。来源：代码里的 `// ia[...]` 注释；
     重新生成：cargo run -p lumilio-docgen -- ia。约定见技能 lumilio-ia-paths。 -->
# 发现 · 已实现的用户路径

表里每一行都有对应的实现；没有的就是没做。

| 操作 | 层 / 组件 | 结果与反馈 | 备注 | 实现 |
|---|---|---|---|---|
| 依赖提示 | 安装 Mod 前的弹窗 | 列出目标游戏还缺的必需依赖（默认勾选；没有适合版本的标明且不能勾；「只安装它」跳过）；也列可选依赖（默认不勾）并警告与已装 Mod 不兼容；依赖先装，每个是动态里的一条任务 | 仅 Mod | `lumilio-ui/src/features/discover/dependencies.rs` › `DependencyPrompt::open` |
| 画廊 | 详情页「画廊」页签（有图才出现）：卡片带标题、说明、日期 | 点一张在页内放大，可前后翻、在浏览器打开、关闭 |  | `lumilio-ui/src/features/discover/detail/gallery.rs` › `ProjectDetailView::gallery` |
| 安装整合包 | 详情页主按钮「安装为新游戏」 | 新建游戏，完成后 toast 可“打开” |  | `lumilio-ui/src/features/discover/detail/header.rs` › `ProjectDetailView::install_label` |
| 详情页安装按钮 | 主按钮：安装 / 安装中 / 更新 / 已安装 | 目标游戏已有的才出现后几种；有更新时可以更新 |  | `lumilio-ui/src/features/discover/detail/header.rs` › `ProjectDetailView::install_label` |
| 重新安装当前版本 | 详情页主按钮旁的下拉菜单「重新安装当前版本」 | 重新下载当前已装的版本并替换，禁用的文件保持禁用 |  | `lumilio-ui/src/features/discover/detail/header.rs` › `ProjectDetailView::installed_menu` |
| 切换已安装的版本 | 详情页主按钮旁的下拉菜单「切换版本」 | 打开版本页，保留当前筛选，在列表里选择另一版 |  | `lumilio-ui/src/features/discover/detail/header.rs` › `ProjectDetailView::installed_menu` |
| 详情页右键菜单 | 在页头上右键：安装 / 在（来源）中打开 / 复制链接 | 与「⋯」菜单同效 |  | `lumilio-ui/src/features/discover/detail/header.rs` › `ProjectDetailView::header` |
| 翻译 / 显示原文 | 详情页安装键左侧 · Languages 图标键 | 开启与翻译中用主题强调色；再按恢复正文原文；简介自动用 MCIM，没有时用 launcher.lumilio.org，标题不翻译 |  | `lumilio-ui/src/features/discover/detail/translation.rs` › `ProjectDetailView::translate_key` |
| 安装指定版本 | 详情页版本行「安装」/「切换」/「已安装」 | 后台任务；已装的这一版显示已安装，已装别的版本显示切换（换成这一版）；与目标游戏不兼容的版本禁用 |  | `lumilio-ui/src/features/discover/detail/versions.rs` › `ProjectDetailView::version_action` |
| 安装整合包的指定版本 | 整合包详情页版本行「安装」 | 把这一版装成新游戏（主按钮装最新版）；后台任务，完成后 toast 可“打开”；安装中禁用 |  | `lumilio-ui/src/features/discover/detail/versions.rs` › `ProjectDetailView::version_action` |
| 版本筛选 | 版本页签顶部一行：发布渠道（正式 / 测试 / 早期）、加载器、添加游戏版本（可搜索），已选的游戏版本是可点掉的标签 | 列表即时过滤；有当前游戏时默认筛到这个游戏的版本和加载器（整合包除外），可以清除或更改 |  | `lumilio-ui/src/features/discover/detail/versions.rs` › `ProjectDetailView::filter_bar` |
| 另存为文件 | 详情页版本行「另存为」图标 | 选位置下载，任何类型，包括整合包文件 |  | `lumilio-ui/src/features/discover/detail/versions.rs` › `ProjectDetailView::versions` |
| 安装（最新兼容版本） | 结果行「安装」 | 后台任务，toast“开始安装”，完成 toast，期间按钮显示「安装中…」；Mod 先过依赖提示 |  | `lumilio-ui/src/features/discover/view/card.rs` › `install_control` |
| 已安装状态 | 结果行「已安装」/「更新」 | 目标游戏已有的（按正在浏览的来源识别）显示「已安装」；有更新显示「更新」，点了用新版本替换旧文件；详情页主按钮同样变化 | 只认这个来源认得的文件 | `lumilio-ui/src/features/discover/view/card.rs` › `install_control` |
| 打开项目详情 | 点结果行 | 详情页（进历史） |  | `lumilio-ui/src/features/discover/view/card.rs` › `result_row` |
| 结果行右键菜单 | 在（来源）中打开 / 复制链接 | 浏览器打开项目页，或把项目页地址放进剪贴板并提示 |  | `lumilio-ui/src/features/discover/view/card.rs` › `result_row` |
| 分页 | 列表上方的页码键 | 翻页并回到列表顶部的第一行 |  | `lumilio-ui/src/features/discover/view/results.rs` › `pager` |
| 没有内容源 | 搜索结果区整页提示 | 说明没有可用的内容源，指向设置里的插件页；打开内容源后重新搜索 |  | `lumilio-ui/src/features/discover/view/results.rs` › `discover` |
| 连不上 | 搜索失败的整页提示 | 说明连不上正在浏览的来源，附技术详情；改任何条件会再试一次 |  | `lumilio-ui/src/features/discover/view/results.rs` › `discover` |
| 在来源网站浏览 | L2 ⋯ 菜单「在（来源）中浏览」 | 浏览器打开这个来源当前类型的列表页 |  | `lumilio-ui/src/features/discover/view/results.rs` › `discover` |
| 分类 | L3 标签：整合包 / Mod / 资源包 / 光影（游戏页进入时去掉整合包，原版游戏再去掉 Mod） | 切换搜索的项目类型并重新搜索；类型一换，排序回到相关度、搜索词清空 |  | `lumilio-ui/src/features/discover/view/results.rs` › `discover` |
| 搜索 | L3 搜索框（回车确认，有清除键） | 按关键词搜索正在浏览的来源 |  | `lumilio-ui/src/features/discover/view/results.rs` › `discover` |
| 排序 / 显示数量 | L4 两个下拉：相关度、下载量、关注数、发布时间、更新时间（只列来源支持的）；每页 5 / 10 / 15 / 20 / 50 / 100 | 重新搜索；按发布时间排序时结果行显示发布时间，其余显示更新时间；按关注数排序时显示关注数，其余显示下载量 |  | `lumilio-ui/src/features/discover/view/results.rs` › `discover` |
| 高级排除 | 筛选栏「高级排除」：光敏性触发、AI、广告、遥测等 | 选择会被记住；第一次选「光敏性触发」弹出提示，可选不再提示 |  | `lumilio-ui/src/features/discover/view/sidebar.rs` › `advanced_body` |
| 切换来源 | L4 筛选侧栏顶部的分段键：Modrinth / CurseForge（只开了一个来源时不显示） | 在这个来源重新搜索：搜索词、类型和游戏版本保留，加载器、分类和排序重新开始；筛选项换成这个来源的；记住下次打开的来源 |  | `lumilio-ui/src/features/discover/view/sidebar.rs` › `source_segments` |
| 窄窗口里的筛选 | L4 排序方式左边的「筛选」键（窗口窄到放不下筛选栏时，筛选栏收进这里；键上的数字是选了几项） | 弹出面板，内容和筛选栏一样，太长时在面板里滚动；点面板外面或按 Esc 关闭 |  | `lumilio-ui/src/features/discover/view/sidebar.rs` › `filters_key` |
| 隐藏已安装 | 筛选栏顶部开关（整合包页，或从游戏页进入时） | 搜索时排除已有的整合包 / 目标游戏已装的项目；整合包页的选择会被记住 |  | `lumilio-ui/src/features/discover/view/sidebar.rs` › `filters` |
| 筛选 | 右侧丝印编号筛选栏，按类型分区、可折叠：游戏版本（可搜索，可显示全部版本）、加载器（常用在前，「显示更多」）、类别、运行环境、许可证、高级排除；每个选项点一下为「要」，点 ⊘ 为「不要」 | 重新搜索；游戏提供的版本和加载器带锁 |  | `lumilio-ui/src/features/discover/view/sidebar.rs` › `filters` |
| 光敏性提示 | 第一次选「高级排除 · 光敏性触发」时的弹窗 | 说明这个筛选只依据作者的声明，不能保证安全；可选「知道了，不再提示」 |  | `lumilio-ui/src/photosensitivity.rs` › `warn` |
| 锁定目标（从游戏页进入） | 游戏页内容标签「浏览 Mod / 资源包 / 光影」 | 发现页进入「为这个游戏浏览」：页头写明游戏，类型预选，版本和加载器筛选锁定；那个游戏成为当前游戏（芯片、继续与下次启动一致）；在芯片里换成别的游戏就退出锁定 |  | `lumilio-ui/src/shell/instance.rs` › `Page::answer` |
