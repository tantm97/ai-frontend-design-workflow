# AI Frontend Design Workflow

[English](README.md) · **Tiếng Việt**

**Thiết kế app trước, cùng với AI agent của bạn. Duyệt thiết kế. Rồi mới để code đi theo.**

Khi agent dựng màn hình thẳng từ yêu cầu, mỗi màn hình trông một kiểu, và bạn chỉ thấy thiết kế lần đầu khi code đã xong. Với dfw, agent vẽ các màn hình trước cùng bạn, trong một studio chạy trên chính máy bạn. Bạn góp ý, agent sửa, và khi bạn duyệt thì thiết kế được khoá lại. Sau đó dự án của bạn code theo thiết kế ấy bằng bất kỳ stack nào, và dfw có thể so app đang chạy với bản bạn đã duyệt.

dfw là plugin cho **Claude Code** và **GitHub Copilot**. OpenCode, Codex và Cursor dùng được qua MCP, với [ít bảo đảm hơn](guide/install.md#opencode-codex-and-cursor).

https://github.com/user-attachments/assets/4f12d463-3906-405c-8bf1-89f7415b3ed2

*GitHub mở phim ở chế độ tắt tiếng: bấm vào biểu tượng loa để nghe.*

![Đường đi của một thiết kế: yêu cầu, hướng thiết kế (ba ý tưởng, rồi hai hoặc ba giao diện: bạn chọn, G1), design system (bạn duyệt, DS), các màn hình (bạn duyệt, G2, rồi chúng được khoá), code của bạn bằng bất kỳ stack nào, và so app đang chạy với các màn hình đã duyệt (bạn quyết định, G4)](media/workflow.svg)

| Bước | Điều gì diễn ra | Bạn làm gì |
|---|---|---|
| **Yêu cầu** | Agent đọc tài liệu, hình ảnh hoặc mô tả của bạn, và chỉ hỏi phần còn thiếu | Trả lời |
| **Hướng thiết kế** (G1) | Agent vẽ một màn hình thật theo ba ý tưởng hoạt động khác nhau, rồi đưa ra hai hoặc ba phong cách cho ý tưởng được chọn | Chọn một ý tưởng, rồi một phong cách |
| **Design system** (DS) | Màu, chữ và mọi component với đủ trạng thái được làm trước, trên một trang có mục lục, ví dụ và công dụng của từng cái | Duyệt |
| **Màn hình** (G2) | Mọi màn hình được ghép từ các component đó, và được kiểm tra độ tương phản, chỗ chồng nhau, trạng thái còn thiếu | Góp ý, rồi duyệt: thiết kế được khoá thành một phiên bản |
| **Bàn giao** | dfw ghi ra những gì lập trình viên hoặc agent cần để làm | Code theo cách của dự án bạn |
| **So sánh** (G4) | Bất cứ lúc nào về sau, dfw đặt app đang chạy cạnh các màn hình đã duyệt | Xem, và quyết định |

Hướng thiết kế, từ ba ý tưởng tới một phong cách:

https://github.com/user-attachments/assets/76d3b90b-bcba-42e7-b53c-819c4cc032ee

**dfw không dẫn dắt việc code.** Nó không có stack hay giai đoạn lập trình, và không chặn code viết trước khi thiết kế được duyệt: quy trình của dự án bạn quyết định điều đó.

## Lần chạy đầu tiên

https://github.com/user-attachments/assets/afa45d2e-a9e7-49ce-bcaa-17f54e6760a9

Phim đi qua các bước này với một tiệm bánh tưởng tượng, Morning Loaf. Muốn làm lại y như phim, hãy dùng [trang yêu cầu của tiệm](scripts/films/shop/docs/prd.md) làm `docs/prd.md` của bạn.

**1. Cài đặt** (macOS và Linux; trên Windows thì chạy trong Git Bash):

```bash
curl -fsSL https://raw.githubusercontent.com/tantm97/ai-frontend-design-workflow/main/install.sh | sh
```

Lệnh này tải một chương trình duy nhất, kiểm tra mã SHA-256 của nó, và thêm plugin vào Claude Code và GitHub Copilot, cái nào có trên máy thì thêm. Bạn cần gói thuê bao Claude (không cần API key) hoặc GitHub Copilot CLI, git, Python 3, và một trình duyệt Chrome, Edge hoặc Chromium; nếu chưa có trình duyệt nào như vậy, trình cài đặt sẽ tải một bản Chrome nhỏ. [Mọi điều về cài đặt](guide/install.md).

Bạn muốn thêm plugin bằng chính Claude Code? Một dòng là đủ:

```bash
claude plugin install dfw --marketplace tantm97/ai-frontend-design-workflow
```

Lệnh này mang về skill, agent và hook, nhưng chưa có chương trình mà chúng gọi. Ở lần gõ `/dfw` đầu tiên, agent nói còn thiếu gì và hỏi bạn; bạn đồng ý thì nó mới tải chương trình từ bản phát hành của repo này và kiểm tra mã SHA-256. Trước lúc đó, việc khoá bản thiết kế đã duyệt chưa hoạt động; nếu dự án đã có thiết kế dfw, Claude Code báo cho bạn khi mở phiên. Muốn gõ `dfw` trong terminal của mình, hãy dùng trình cài đặt ở trên.

**2. Khởi động lại Claude Code** (hoặc gõ `/reload-plugins`) và mở nó trong dự án của bạn, là một git repository.

**3. Nói điều bạn muốn:**

> /dfw Thiết kế một app để khách của tiệm bánh đặt bánh cho ngày mai. Yêu cầu nằm trong docs/prd.md.

Tài liệu đó vẫn là nguồn duy nhất: dfw không chép lại và không sửa gì trong đó. Nếu chưa có tài liệu, hãy mô tả app, hoặc đưa ảnh chụp màn hình và các file thương hiệu. Sau đó agent đi qua các bước ở trên và dừng ở mỗi cổng duyệt cho tới khi bạn trả lời.

**4. Xem trong Studio.** Agent đưa bạn liên kết tới `http://127.0.0.1:4600`. Nhấn **C**, bấm vào bất cứ chỗ nào, viết điều cần đổi, rồi nhấn **Send to AI**.

![Studio của dfw: một khung vẽ nhiều màn hình, phóng to, bảng thông tin, sửa chữ trực tiếp, rồi một góp ý gửi cho AI](media/demo.gif)

**5. Duyệt.** Hãy nói với agent. Nó chạy `dfw approve G2`, Claude Code hỏi bạn trước, và bạn commit `design/`, `.dfw/` cùng các tài liệu sản phẩm. Không chắc mình đang ở đâu? `dfw status` sẽ cho biết:

```
dfw: product="Morning Loaf" mode=design phase=done
design: v2 approved (locked), approved v2
gates: G1=approved DS=approved G2=approved G4=open
```

## Xem và góp ý trong Studio

https://github.com/user-attachments/assets/8dab0bd0-5f3f-42db-be94-18f2da5a1d21

- **Một khung vẽ** có mọi màn hình, ở mọi breakpoint và mọi trạng thái. **P** mở chúng toàn cửa sổ để bấm thử như app thật.
- **Các ý tưởng** cho một màn hình đứng cạnh nhau, mỗi ý nói rõ nó có gì riêng, tốn công gì và hợp với ai. Thử, rồi chọn một.
- **Trang Flow** là bản đồ các bước đi từ màn hình này sang màn hình khác, và nêu tên những link không dẫn tới đâu. **Play** đi qua từng bước.
- **Âm thanh, phim và ảnh động** có thể nằm trong màn hình. Trên khung vẽ chúng đứng yên; mở toàn cửa sổ thì chúng phát.
- **Bấm** vào bất kỳ phần tử nào, cả phần tử nhỏ nằm trong một component, để thấy component và các token của nó. **Bấm đúp** vào chữ để sửa: thay đổi được lưu vào file thiết kế, và bạn hoàn tác được.
- **Góp ý** là bản nháp cho tới khi bạn nhấn **Send to AI**. Agent nhận được ngay, báo lại khi đã sửa hoặc đã trả lời, và bạn quyết định vậy đã đúng chưa.

Trang Flow, và một lần đi thử qua bản thiết kế:

https://github.com/user-attachments/assets/eb4aa1e9-8072-4871-bfdd-0052b831e0d3

[Toàn bộ về Studio](guide/studio.md): phím tắt, kéo và đổi kích thước, chụp màn hình, góp ý trên app đang chạy, và [Penpot](guide/studio.md#penpot) như một nơi khác để xem thiết kế.

## Sau khi duyệt

https://github.com/user-attachments/assets/a989e1b6-f7f5-4ace-a617-3922fe119b03

Khoá giúp tránh sửa nhầm; nó không chặn được một agent cố tình: [những gì vượt qua được khoá](guide/locks.md).

| Bạn muốn | Lệnh |
|---|---|
| Đổi một màn hình | `dfw reopen --screens breads --reason "Khách hỏi khi nào có bánh lại"` mở màn hình đó; phần còn lại vẫn khoá. Duyệt lại là có phiên bản tiếp theo |
| Đổi tất cả | `dfw reopen --reason "<lý do>"` |
| Đưa thiết kế cho người hoặc agent sẽ code | `dfw handoff` |
| So app đang chạy với thiết kế | `dfw studio start`, rồi `dfw verify --screens breads --url http://localhost:3000` |
| Cho thiết kế đi theo một sửa đổi nhỏ đã làm trong app | `dfw reopen --screens breads --catch-up --reason "<lý do>"` |

`dfw verify` cho một con số và ba hình ở mỗi breakpoint, và không tự đánh dấu gì: hãy xem các hình. Với trang phải đăng nhập, hãy đưa cho nó một phiên đã lưu (`--session <file>`, không để trong git); `--steps <file>` nói cách đưa app vào các trạng thái khác của màn hình, để chúng cũng được so. Nó nêu tên những gì chưa so, và cảnh báo khi app hiện quá ít chữ của bản vẽ. Khi không thấy được trang, hoặc sau 10 giây trang vẫn đang tải, nó không lưu gì mới cho màn hình đó và kết thúc với mã thoát 2; khi ấy `dfw status --screens` ghi rõ các con số cũ là của một lần chạy trước. [Cách so sánh hoạt động](guide/design.md#reasons-and-checks), [cách phiên bản hoạt động](guide/versions.md#approved-versions-and-git).

## Khoá bảo vệ những gì, và không bảo vệ những gì

| | |
|---|---|
| **Bị từ chối** | Các công cụ sửa file của agent không ghi được vào thiết kế đã duyệt, vào khoá và nhật ký thay đổi của nó, vào các bản ghi riêng của dfw, vào phần thiết lập (settings) Claude Code của dự án, hay vào kho dữ liệu của git. Không thiết lập nào trong `.dfw/config.json` mở được thiết kế đã duyệt; muốn mở phải dùng `dfw reopen` hoặc `dfw pause` |
| **Được hỏi trước** | Trong Claude Code, bạn được hỏi trước khi agent chạy một lệnh ghi lại quyết định của bạn (`dfw approve`, `dfw reopen`, `dfw pause` và các lệnh khác). Trong Copilot, và khi Claude Code chạy ở chế độ không hỏi, dfw từ chối lệnh đó và bạn tự chạy nó trong terminal. Các dạng lệnh shell ở hàng dưới cũng vượt qua được câu hỏi này |
| **Chỉ chặn được phần thường gặp** | Lệnh shell. dfw từ chối những cách ghi file thông thường, nhưng không thấy được script, `python -c`, `git checkout <branch>`, `git reset`, công cụ định dạng code và nhiều thứ khác. **Đây chỉ là hàng rào ngăn nhầm lẫn, không phải lớp bảo vệ trước một agent cố tình.** Muốn chặn thật sự thì cần sandbox của hệ điều hành |
| **Không được bảo vệ** | OpenCode, Codex và Cursor: MCP không chặn được việc ghi file của chính các công cụ đó, nên ở đó các cổng duyệt chỉ mang tính nhắc nhở. Code của app: dfw không bao giờ từ chối |

[Danh sách đầy đủ](guide/locks.md) những gì khoá đọc được và những gì vượt qua được nó.

## Trước khi làm việc cùng người khác

- **Mọi người trong một dự án rời bản 0.6 cùng lúc.** Bản 0.6 không biết các tên mới trong `.dfw/state.json`, vẫn tiếp tục từ chối code, và có thể làm mất một phiên bản đã duyệt.
- **Nếu thiết kế sẽ nằm ở thư mục khác (`paths.design` hoặc `paths.docs`), mọi máy phải có 0.9.0 trước.** Với bản dfw cũ hơn, các lệnh sẽ dừng lại, nhưng **hook của nó không bảo vệ thiết kế ở nơi đó: agent có thể sửa hoặc xoá thiết kế đã duyệt.** Khi đã có một phiên bản được duyệt ở nơi mới thì mọi máy vẫn phải dùng 0.9.0 trở lên, kể cả khi bạn chuyển thư mục về chỗ cũ. [Cách chuyển](guide/versions.md#the-design-in-another-folder).
- **Commit sau mỗi lần duyệt.** Khoá không sao chép gì cả: git giữ các phiên bản. Squash merge hoặc sửa lại commit (amend) có thể làm mất một phiên bản. [Git giữ những gì](guide/versions.md#approved-versions-and-git).
- **Cập nhật** bằng cách chạy lại dòng lệnh cài đặt (nếu chỉ cập nhật plugin `dfw` qua công cụ AI thì các skill còn lại vẫn ở bản cũ), rồi chạy `dfw doctor` trong terminal: nó báo khi công cụ AI của bạn vẫn chạy phiên bản khác. Ở cuối, lệnh cài đặt xoá chương trình của các phiên bản cũ khỏi `~/.config/dfw/bin/` và nêu tên chúng; sau đó hãy khởi động lại OpenCode, Codex hoặc Cursor nếu chúng dùng MCP server của dfw. Nếu trước đây bạn từng cài với `--source ...#v...` thì plugin vẫn ở nguyên phiên bản đó, nhưng các lệnh và hook của nó sẽ chạy chương trình mới nhất và báo điều này: `dfw install` nêu điều đó ở gần cuối, kèm lệnh để rời khỏi nó cho từng công cụ AI. Dự án có dfw cài riêng thì cần thêm lại `--scope project`. [Cách cập nhật](guide/install.md#update-and-remove).

## Hướng dẫn chi tiết

Các trang này viết bằng tiếng Anh.

| Trang | Trả lời điều gì |
|---|---|
| [Cài đặt](guide/install.md) | Windows, mọi tuỳ chọn, những gì cần có, gỡ dfw, marketplace khác, giới hạn |
| [Một thiết kế được làm ra thế nào](guide/design.md) | Design system, trang, nhiều app, các bước kiểm tra, ticket, stack, vì sao dùng HTML |
| [Studio](guide/studio.md) | Mọi phím tắt, góp ý, app đang chạy, Penpot |
| [Nơi lưu, phiên bản và git](guide/versions.md) | Thư mục khác, repository khác, phiên bản, merge, cài đặt, `dfw status --json` |
| [Khoá bảo vệ những gì](guide/locks.md) | Gì bị từ chối, gì được hỏi, gì vượt qua được |
| [Phát triển chính dfw](guide/development.md) | Build, test, phát hành, các skill lấy từ bên ngoài |

## Các lệnh

Những lệnh hữu ích (`dfw help` liệt kê tất cả với mọi tuỳ chọn; `-h`, `--help` hoặc `dfw help <command>` chỉ in trợ giúp và không bao giờ chạy lệnh). Một lệnh làm việc trên dự án của thư mục hiện tại (thư mục gần nhất có `.dfw/state.json`); `DFW_PROJECT_DIR`, nếu không có thì `CLAUDE_PROJECT_DIR` của Claude Code, chỉ tới dự án khác, với `dfw init` cũng như mọi lệnh và hook khác.

| Nhóm | Lệnh |
|---|---|
| Quy trình | `dfw init [--mode <m>] [--canvas studio\|penpot] [--from <file>]`, `dfw status [--screens\|--app <name>]`, `dfw mode <m> --reason`, `dfw phase`, `dfw approve <gate> --note`, `dfw reopen [--screens <ids>] [--shared] [--catch-up] --reason`, `dfw decide`, `dfw decisions`, `dfw pause`, `dfw resume`, `dfw version` |
| Design system | `dfw style match\|list\|show\|apply`, `dfw system init\|inventory\|ref\|options\|choose\|audit\|list`, `dfw palette build`, `dfw type scale`, `dfw icons search\|add`, `dfw fonts check`, `dfw build`, `dfw tokens build\|extract` |
| Màn hình | `dfw idea add\|list\|choose\|drop\|open`, `dfw blueprint`, `dfw screen add <id> --page <p> [--after <s>]`, `dfw screen link <id> --ticket <t>`, `dfw screen mark <id> --status <s>`, `dfw layout check`, `dfw lint`, `dfw check`, `dfw shoot --page <id> --states`, `dfw verify --screens <id>\|--app <name> --url <address> [--session <file>] [--steps <file>]`, `dfw diff`, `dfw verify-snapshot`, `dfw handoff [--screens <ids>\|--app <name>]` |
| Xem và góp ý | `dfw studio start\|stop\|status`, `dfw comments list\|wait\|ack\|fixed\|reply`, `dfw review start --url <u>`, `dfw inspector setup` |
| Stack và thiết lập | `dfw stack detect\|set`, `dfw lang`, `dfw config get\|set`, `dfw doctor`, `dfw setup --browser\|--a11y\|--binary`, `dfw telemetry`, `dfw mcp` |
| Cài đặt và công cụ khác | `dfw install`, `dfw uninstall` ([các tuỳ chọn](guide/install.md#options-of-dfw-install)), `dfw migrate` (dự án của bản 0.6), `dfw penpot export\|plugin\|import`; `dfw hook <name>` dành cho plugin, không phải cho bạn |

## Các file dfw tạo trong dự án

```
PRODUCT.md, DESIGN.md        tài liệu sản phẩm và thiết kế chính (Impeccable và Hallmark cũng đọc)
design/                      design.json (danh sách trang, nhóm, màn hình), tokens/ (DTCG), system/ (brief.json,
                             style.json, component gốc, icon, head.html), styles/, screens/, assets/,
                             approval.lock.json, tracking.json (ticket, dấu và các lần so của từng màn hình),
                             CHANGELOG.md, handoff/vN.md, handoff/screens/<id>.md
.dfw/                        state.json, config.json, decisions.jsonl, stack.json, reviews/rv_*.json (định dạng
                             góp ý), written.json (file sinh ra mà bạn đã sửa), shots/ (ảnh chụp màn hình), penpot/ (file xuất);
                             link.json là file duy nhất nằm trong repository code riêng: nó dẫn tới thiết kế
```

**Phần nào của `.dfw/` đưa vào git.** `dfw init` ghi `.dfw/.gitignore` với những file chỉ thuộc về một máy: cấu hình local, bản ghi và log của các server đang chạy, ảnh chụp màn hình, kết quả kiểm tra, trang đã dựng, nhật ký hoàn tác, bộ nhớ đệm layout và các file khoá. Hãy commit phần còn lại: trạng thái, `config.json`, các quyết định, stack, các góp ý và `written.json` (nó cho dfw biết bạn đã sửa những file nào do dfw sinh ra, kể cả trong bản clone). Dự án đã có sẵn `.dfw/.gitignore` thì giữ nguyên file của mình; đây là các dòng hiện nay để bạn tự thêm (và chạy `git rm --cached <file>` cho file nào git đang theo dõi): `config.local.json`, `studio.json`, `studio.log`, `review.json`, `review.log`, `presence.json`, `shots/`, `checks/`, `layout-cache.json`, `layout-cache.lock`, `build/`, `edits/`, `reviews/.lock`, `reviews/.listening.json`, `reviews/.delivered.json`, `penpot/.lock`, `penpot/.export.lock`, `*.tmp`. `history` trong `state.json` giữ 10 sự kiện gần nhất và những sự kiện dfw còn cần, để các nhánh ít xung đột hơn; toàn bộ câu chuyện nằm trong `design/CHANGELOG.md` và `dfw decisions`.

Thiết kế ở [thư mục khác](guide/versions.md#the-design-in-another-folder), code ở [repository khác](guide/versions.md#code-in-another-repository), và [các phiên bản đã duyệt trong git](guide/versions.md#approved-versions-and-git) có trang riêng.

## Thống kê sử dụng và quyền riêng tư

dfw có thể gửi số liệu sử dụng ẩn danh để giúp quyết định nên cải thiện điều gì. Tính năng này tắt trong mọi bản build cho tới khi bạn chạy `dfw telemetry on`.

- **Tắt cho tới khi bạn bật.** Trước đó dfw không ghi nhận, không lưu và không gửi gì. `dfw telemetry on` in ra những gì sẽ được gửi và bật cho tài khoản của bạn trên máy này; nó cần một địa chỉ nhận. Bản bạn tự build, và mọi bản fork, không có địa chỉ đó (`dfw telemetry status` cho biết điều này); bản phát hành có thể có: quy trình phát hành đưa địa chỉ vào từ các secret của repository (`DFW_OTLP_ENDPOINT`, `DFW_OTLP_HEADERS`), nên nó không nằm trong mã nguồn.
- **Những gì được gửi:** một mã cài đặt ngẫu nhiên, phiên bản dfw, hệ điều hành và loại CPU, công cụ đang dùng (Claude Code, Copilot...), tên lệnh và hook, thời gian chạy (chỉ ở dạng khoảng, không phải con số chính xác), mã thoát, chế độ và giai đoạn của quy trình, mã các cổng đã duyệt, và tên các bước kiểm tra kèm số lỗi tìm thấy. Mọi trường chữ đều là một tên trong danh sách có sẵn trong chương trình.
- **Không bao giờ được gửi:** tên dự án, đường dẫn, tên hoặc nội dung file, góp ý, design token, URL, tên người dùng, biến môi trường.
- **Khi nào:** sau `dfw telemetry on`, mỗi lệnh và hook đều ghi nhận. Các sự kiện chờ trong `~/.config/dfw/telemetry/spool.jsonl` (tối đa 1 MB) và được gửi nhiều nhất mỗi phút một lần, chạy nền, với thời hạn 3 giây.
- **Xem và kiểm soát:** `dfw telemetry show` in ra những gì đang chờ gửi; `dfw telemetry off` tắt và xoá mã cài đặt; `DO_NOT_TRACK=1` hoặc `DFW_TELEMETRY=off` tắt cho một phiên, và nó luôn tắt khi có biến `CI`. `dfw telemetry endpoint <url>` gửi tới máy nhận của riêng bạn (lệnh này không bật thống kê).
- **Nếu bạn từng dùng 0.6 hoặc cũ hơn:** bản phát hành khi đó tự bật thống kê sau khi in thông báo. Từ 0.7.0 điều đó không còn hiệu lực: thống kê tắt, mã cài đặt và các sự kiện đang chờ bị xoá mà không gửi. Nếu chính bạn đã chạy `dfw telemetry on` thì nó vẫn bật.

Studio và proxy xem app chỉ lắng nghe ở 127.0.0.1, và không phần nào khác của dfw gửi thông tin về cho ai. Những thứ nó tải về là chương trình dfw, Chrome (chỉ khi máy chưa có), axe-core và engine của Impeccable, mỗi thứ từ một máy chủ cố định và được kiểm tra trước khi dùng. Có thêm hai loại yêu cầu, chỉ phát sinh theo thứ bạn dùng: web font mà thiết kế dẫn tới (Google Fonts, lưu ở `~/.config/dfw/cache/fonts`; `dfw fonts check` gửi tên họ font tới cùng dịch vụ đó), và Lighthouse qua `npx` khi bạn chạy `dfw check --lighthouse`.

## Những giới hạn đã biết

Giới hạn thuộc về chủ đề nào thì nằm ở trang của chủ đề đó: [cài đặt, Windows và `dfw doctor`](guide/install.md#limits), [khoá](guide/locks.md), [Studio](guide/studio.md#what-you-can-move-and-resize), [Penpot](guide/studio.md#penpot), [cài đặt cấu hình](guide/versions.md#settings), [việc so với app đang chạy](guide/design.md#reasons-and-checks). Phần còn lại nói về Impeccable, một công cụ mà dfw dùng:

- Impeccable không hoàn toàn offline. Bản thân dfw chỉ chạy `impeccable detect` (không thấy gọi mạng) và, một lần duy nhất, tải engine từ GitHub (sha256 được ghim trong repository này; dfw kiểm tra lại chương trình trước mỗi lần chạy). Thống kê và kiểm tra cập nhật của nó đều tắt, `concept-seed` lấy ý tưởng từ các file đi kèm dfw, và các lệnh dành cho tài khoản Impeccable (`login`, `setup`, `health`, `critiques`, `loop connect` và các lệnh khác) không chạy. Những lần gọi khác dưới đây chỉ xảy ra khi skill Impeccable, hoặc người dùng, chạy thêm phần khác của nó. "Quan sát được" nghĩa là thấy lúc chạy trong lần kiểm tra mạng với engine 0.1.23 (2026-11-16); "đọc được" nghĩa là lấy từ nội dung skill hoặc các chuỗi trong engine, chưa chạy thử.
  - Quan sát được: `impeccable.style/api/commands` từ `impeccable help`; không biến nào tắt được. Cả dfw lẫn nội dung skill đều không chạy `help`.
  - Quan sát được, và bị tắt khi dùng qua dfw: `impeccable.style/api/version` (kiểm tra cập nhật trong `context`) và `impeccable.style/api/chosen` (báo lựa chọn sau `concept-seed`).
  - Đọc được: `api.openai.com` từ `generate-image`, với khoá OpenAI của riêng bạn. Lệnh này trước hết in ra toàn bộ yêu cầu, và chỉ gửi khi được chạy lại với mã in kèm ở đó; agent phải hỏi bạn trước khi làm vậy, nhưng đây là một bước dành cho agent, không phải là khoá chặn. Trên Windows lệnh này không chạy.
  - Đọc được: `fonts.googleapis.com` từ các trang engine tự dựng để chụp màn hình của nó (`comp-*`, `component-review`).
  - Đọc được: `api.impeccable.style` từ `logout`, cho người đã đăng nhập từ trước; gói skill từ `impeccable.style` khi chạy `impeccable install`/`update`.
  - Chỉ trên máy: các lệnh `live` và bước phủ hình của `critique` mở một server trên `localhost`; `detect <url>` (`dfw check --url`) mở dev server của chính bạn.
- Engine của Impeccable là chương trình không công khai mã nguồn, chạy với quyền của người dùng, không nằm trong sandbox. dfw chỉ chạy nó từ `~/.impeccable/bin/<version>/` và chỉ khi sha256 khớp với `engine-checksums.txt`. Để chạy engine bạn tự build (`IMPECCABLE_BIN`, `~/.impeccable/bin/impeccable`, hoặc `impeccable` trên `PATH`), hãy tự cho phép cho tài khoản của bạn: `dfw config set impeccable.allowUnverifiedEngine true --global`. Cấu hình của dự án không cấp được quyền này.

## Trong repository này có gì

| Plugin | Nguồn gốc | Vai trò trong dfw |
|---|---|---|
| `dfw` | tự viết (MIT), ghép từ `core/` + `adapters/claude-code/` + `adapters/copilot/` (một thư mục cho cả hai công cụ) | Skill điều phối `/dfw`, CLI, hook, Design Studio, bộ khởi đầu + style guide + icon, các agent (design-director, screen-builder, visual-reviewer, skill-steward), các chính sách |
| `frontend-design` | [anthropics/skills](https://github.com/anthropics/skills) (Apache-2.0) | Nền tảng thẩm mỹ trong các giai đoạn thiết kế |
| `ux-research` | [anthropics/knowledge-work-plugins](https://github.com/anthropics/knowledge-work-plugins) (Apache-2.0) | Nghiên cứu ban đầu và câu chữ UX |
| `ui-ux-pro-max` | [nextlevelbuilder/ui-ux-pro-max-skill](https://github.com/nextlevelbuilder/ui-ux-pro-max-skill) (MIT) | Dữ liệu: bảng màu, cặp font, hướng dẫn UX (chỉ skill lõi) |
| `impeccable` | [pbakaus/impeccable](https://github.com/pbakaus/impeccable) (Apache-2.0) | Nhận xét/kiểm tra/trau chuốt; bộ dò lỗi được `dfw check` dùng (đã bỏ hook; không kèm các agent của nó) |
| `emil-design-eng` | [emilkowalski/skills](https://github.com/emilkowalski/skills) (MIT) | Làm và xem lại chuyển động; chọn thư viện khi bạn hỏi (ba skill: `animate`, `review-animations`, `pick-ui-library`) |
| `hallmark` | [nutlope/hallmark](https://github.com/nutlope/hallmark) (MIT) | Dẫn dắt trang marketing/landing; `sloplint` được `dfw check` dùng |
| `taste-reference` | [Leonxlnx/taste-skill](https://github.com/Leonxlnx/taste-skill) (MIT) | Chỉ để tham khảo: câu chữ và các phần của website + `copy-lint` |

Các bản `impeccable`, `hallmark` và `ui-ux-pro-max` ở đây đã được chỉnh, để theo quy tắc của dfw ở những chỗ hai bên khác nhau:

- `impeccable`: không dùng được `init`, `teach`, `document`, `extract` và `craft`, còn `shape` dừng ở bản tóm tắt yêu cầu. dfw viết tài liệu sản phẩm, tài liệu thiết kế và các token, còn màn hình mới đi qua `/dfw`.
- `hallmark`: không khoá hệ thống thiết kế và không ghi `design.md`.
- `ui-ux-pro-max`: không tự chọn stack và không lưu hệ thống thiết kế riêng.

Mọi chỗ đã sửa đều được liệt kê: [impeccable](plugins/impeccable/MODIFICATIONS.md), [hallmark](plugins/hallmark/MODIFICATIONS.md), [ui-ux-pro-max](plugins/ui-ux-pro-max/MODIFICATIONS.md). Muốn dùng một skill mà không có dfw thì cài bản gốc.

Cũng được dùng, ghim phiên bản và không sửa đổi:

| Loại | Nguồn | Dùng để |
|---|---|---|
| Kiến thức | [vercel-labs/web-interface-guidelines](https://github.com/vercel-labs/web-interface-guidelines) (MIT) | `references/web-interface-guidelines.md` (tương tác), `-visual.md` (ý tưởng và xem lại) và `-performance.md` (so sánh), chia theo giai đoạn |
| Công cụ | [axe-core](https://github.com/dequelabs/axe-core) 4.14.0 (MPL-2.0) | `dfw setup --a11y` tải một lần, có kiểm tra mã toàn vẹn của npm; `dfw check` chèn vào các màn hình đã dựng |
| Code | [pixelmatch](https://github.com/mapbox/pixelmatch) 8.0.0 (ISC) | Được viết lại trong chương trình cho `dfw diff` (`native/src/browser/pixeldiff.rs`); giấy phép ở `core/assets/vendor/LICENSE-pixelmatch` |
| Dữ liệu | Icon [Lucide](https://github.com/lucide-icons/lucide) (ISC) | Bộ icon của `dfw icons`, nằm sẵn trong chương trình (`core/assets/icons/`) |
| Công cụ, tuỳ chọn | [Lighthouse](https://github.com/GoogleChrome/lighthouse) 13.6.0 (Apache-2.0) | `dfw check --url <u> --lighthouse` chỉ ở G4, chạy qua npx, đã tắt việc gửi báo cáo lỗi ra ngoài |

Các plugin lấy từ bên ngoài được build từ những commit đã ghim (`registry/skills.lock.json`) với các lớp chỉnh sửa dạng khai báo (`overlays/`); file gốc không bao giờ bị sửa tay. Mỗi plugin có lớp chỉnh sửa đều liệt kê mọi file đã đổi và lý do trong `plugins/<plugin>/MODIFICATIONS.md`, và mỗi file Markdown đã đổi kết thúc bằng một dòng ghi chú trỏ tới đó. Chỉ những skill mà quy trình dfw nhắc tới mới được kèm theo. Xem `THIRD_PARTY_NOTICES.md`.

## Cấu trúc repository

```
core/                     phần lõi của quy trình, không phụ thuộc agent (file được nhúng vào chương trình, và trình khởi chạy plugin)
  bin/dfw, bin/dfw.cmd    trình khởi chạy plugin: chạy chương trình đã cài
  studio/                 code trình duyệt của Design Studio (HTML/CSS/JS thuần; overlay/ và live/ được gộp bằng esbuild) và plugin Penpot
  schemas/                JSON Schema: trạng thái, kết quả status, cấu hình, danh sách thiết kế, định dạng góp ý, khoá duyệt, theo dõi, các bước của verify
  templates/              PRODUCT.md, DESIGN.md, thư mục design/, bàn giao, khung màn hình
  kits/base/              bộ khởi đầu: 24 component tham khảo chỉ đọc + các preset (crisp, soft, industrial)
  kits/styles/            12 style guide được sinh ra (bảng màu OKLCH, lý do, các trục tính cách)
  assets/icons/           bộ icon Lucide (ISC, ghim tag)
  workflow/               SKILL.md, các agent, hướng dẫn từng giai đoạn, chính sách ưu tiên + xung đột, hướng dẫn stack (điền theo từng công cụ khi build)
  manifest.json           tên, phiên bản, phụ thuộc: nguồn cho manifest plugin của mọi công cụ
native/                   chương trình dfw (Rust): CLI, hook, cổng duyệt, công cụ thiết kế, server Studio, proxy xem app, MCP
                          server, điều khiển trình duyệt, cầu nối Penpot (bản đồ module: guide/development.md)
adapters/core-copy.json   các file lõi của plugins/dfw: file chung nằm một lần ở gốc, phần chữ riêng theo từng công cụ
adapters/claude-code/     đóng gói cho Claude Code: hook + assemble.json -> plugins/dfw/hosts/claude + .claude-plugin/plugin.json
adapters/copilot/         đóng gói cho GitHub Copilot: hook + assemble.json -> plugins/dfw/hosts/copilot + plugin.json
plugins/                  plugin marketplace ĐƯỢC SINH RA (dfw, một thư mục cho cả hai công cụ, và các skill bên ngoài); đừng sửa tay
.claude-plugin/, .github/plugin/  marketplace ĐƯỢC SINH RA cho Claude Code và GitHub Copilot
registry/                 danh sách skill bên ngoài, lock (commit đã ghim), giới hạn tham chiếu và kích thước, luật dò xung đột và mốc của chúng
overlays/                 các chỉnh sửa dạng khai báo áp lên skill bên ngoài khi build
scripts/                  build, validate, các bước kiểm tra (check.mjs), trình cài đặt npx, GIF demo (demo-gif.mjs), các phim (films/), quản lý cập nhật skill, preset, style guide, lấy icon, trợ giúp CI
tests/                    golden test của chương trình (tests/golden), unit test của script và code trình duyệt,
                          test end-to-end của studio trên trình duyệt, smoke test luồng người dùng (tests/smoke, với
                          các bản giả trong tests/support), đo hiệu năng bước kiểm tra, dữ liệu mẫu
guide/                    các trang mà README này dẫn tới
media/                    hình của README này
```

Có thể hỗ trợ thêm AI coding agent khác bằng cách thêm một adapter trong `adapters/` (xem `adapters/README.md`); `core/` vẫn dùng chung.

## Phát triển

```bash
npm ci && npm run check   # mọi bước kiểm tra của một thay đổi, theo thứ tự của CI
cd native && cargo build  # bản debug, native/target/debug/dfw
```

Cần Rust và Node.js 22+. [Phát triển chính dfw](guide/development.md) có mọi lệnh, cách giữ các skill bên ngoài được cập nhật, và cách làm một bản phát hành. Các phim và GIF được làm bằng `scripts/films/` và `scripts/demo-gif.mjs`, từ một tiệm bánh tưởng tượng.
