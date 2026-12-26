// ScreenCaptureKit window recorder used by scripts/capture_windows.py.
// Usage: capture_windows_sck <fps> <seconds> <scale> <jpegQuality> <windowID>=<outDir>...
// One process records all windows (concurrent helper processes hang in SCShareableContent).
// Usage: capture_windows_sck --list   prints a JSON array of windows (id, pid, owner, title, onscreen, w, h).
// Usage: capture_windows_sck --wm     prints the on-screen Dock and WindowManager windows (owner, layer, w, h).
// Writes outDir/fNNNNNN.jpg and outDir/timestamps.json, which counts the sample buffers per SCFrameStatus. Stops on timeout, SIGINT, or SIGTERM.
import Foundation
import ScreenCaptureKit
import CoreImage
import CoreMedia
import ImageIO

func statusName(_ raw: Int) -> String {
    switch SCFrameStatus(rawValue: raw) {
    case .complete: return "complete"
    case .idle: return "idle"
    case .blank: return "blank"
    case .suspended: return "suspended"
    case .started: return "started"
    case .stopped: return "stopped"
    default: return "status\(raw)"
    }
}

final class Out: NSObject, SCStreamOutput {
    let dir: String, scale: Double, quality: Double
    var frames: [[String: Any]] = []
    var size = [0, 0]
    var statuses: [String: Int] = [:]
    let ctx = CIContext()
    let lock = NSLock()
    init(dir: String, scale: Double, quality: Double) { self.dir = dir; self.scale = scale; self.quality = quality }
    func stream(_ s: SCStream, didOutputSampleBuffer sb: CMSampleBuffer, of t: SCStreamOutputType) {
        guard t == .screen,
              let arr = CMSampleBufferGetSampleAttachmentsArray(sb, createIfNecessary: false) as? [[SCStreamFrameInfo: Any]],
              let st = arr.first?[.status] as? Int else { return }
        lock.lock(); statuses[statusName(st), default: 0] += 1; lock.unlock()
        guard st == SCFrameStatus.complete.rawValue, let pb = CMSampleBufferGetImageBuffer(sb) else { return }
        let recv = ProcessInfo.processInfo.systemUptime
        let pts = CMTimeGetSeconds(CMSampleBufferGetPresentationTimeStamp(sb))
        var ci = CIImage(cvPixelBuffer: pb)
        if scale != 1 { ci = ci.transformed(by: CGAffineTransform(scaleX: scale, y: scale)) }
        lock.lock(); let i = frames.count; frames.append([:]); size = [Int(ci.extent.width), Int(ci.extent.height)]; lock.unlock()
        let name = String(format: "f%06d.jpg", i)
        let opt = CIImageRepresentationOption(rawValue: kCGImageDestinationLossyCompressionQuality as String)
        try? ctx.writeJPEGRepresentation(of: ci, to: URL(fileURLWithPath: "\(dir)/\(name)"),
                                         colorSpace: CGColorSpace(name: CGColorSpace.sRGB)!, options: [opt: quality])
        lock.lock(); frames[i] = ["file": name, "t_mono": pts, "t_recv_mono": recv, "t_wall": Date().timeIntervalSince1970]; lock.unlock()
    }
}

let a = CommandLine.arguments
if a.count == 2 && a[1] == "--list" {
    // CoreGraphics lists windows without pyobjc and without Screen Recording permission.
    var rows: [[String: Any]] = []
    for w in (CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as? [[String: Any]]) ?? [] {
        guard (w["kCGWindowLayer"] as? Int) == 0, let b = w["kCGWindowBounds"] as? [String: Any] else { continue }
        rows.append(["id": w["kCGWindowNumber"] ?? 0, "pid": w["kCGWindowOwnerPID"] ?? 0,
                     "owner": w["kCGWindowOwnerName"] ?? "", "title": w["kCGWindowName"] ?? "",
                     "onscreen": (w["kCGWindowIsOnscreen"] as? Bool) ?? false,
                     "w": Int((b["Width"] as? Double) ?? 0), "h": Int((b["Height"] as? Double) ?? 0)])
    }
    print(String(data: try! JSONSerialization.data(withJSONObject: rows), encoding: .utf8)!)
    exit(0)
}
if a.count == 2 && a[1] == "--wm" {
    var rows: [[String: Any]] = []
    for w in (CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]]) ?? [] {
        let owner = w["kCGWindowOwnerName"] as? String ?? ""
        guard owner == "Dock" || owner == "WindowManager", let b = w["kCGWindowBounds"] as? [String: Any] else { continue }
        rows.append(["owner": owner, "layer": w["kCGWindowLayer"] ?? 0,
                     "w": Int((b["Width"] as? Double) ?? 0), "h": Int((b["Height"] as? Double) ?? 0)])
    }
    print(String(data: try! JSONSerialization.data(withJSONObject: rows), encoding: .utf8)!)
    exit(0)
}
guard a.count >= 6, let fps = Double(a[1]), let secs = Double(a[2]),
      let scale = Double(a[3]), let quality = Double(a[4]) else { print("bad arguments"); exit(64) }
var jobs: [(UInt32, String, Out)] = []
for t in a[5...] {
    let p = t.split(separator: "=", maxSplits: 1).map(String.init)
    guard p.count == 2, let wid = UInt32(p[0]) else { print("bad target \(t)"); exit(64) }
    try? FileManager.default.createDirectory(atPath: p[1], withIntermediateDirectories: true)
    jobs.append((wid, p[1], Out(dir: p[1], scale: scale, quality: quality)))
}
var stopFlag = false
var exitCode: Int32 = 0
var sigs: [DispatchSourceSignal] = []
for sg in [SIGINT, SIGTERM] {
    signal(sg, SIG_IGN)
    let src = DispatchSource.makeSignalSource(signal: sg, queue: .main)
    src.setEventHandler { stopFlag = true }
    src.resume(); sigs.append(src)
}
let done = DispatchSemaphore(value: 0)
Task {
    var streams: [SCStream] = []
    do {
        let c = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: false)
        for (wid, _, out) in jobs {
            guard let w = c.windows.first(where: { $0.windowID == wid }) else { print("no window \(wid)"); exit(2) }
            let cfg = SCStreamConfiguration()
            cfg.width = Int(w.frame.width); cfg.height = Int(w.frame.height)
            cfg.minimumFrameInterval = CMTime(value: 1, timescale: CMTimeScale(fps))
            cfg.queueDepth = 6; cfg.showsCursor = false
            let s = SCStream(filter: SCContentFilter(desktopIndependentWindow: w), configuration: cfg, delegate: nil)
            try s.addStreamOutput(out, type: .screen, sampleHandlerQueue: DispatchQueue(label: "frames-\(wid)", attributes: .concurrent))
            streams.append(s)
        }
        for s in streams { try await s.startCapture() }
        let end = Date().addingTimeInterval(secs)
        while Date() < end && !stopFlag { try await Task.sleep(nanoseconds: 50_000_000) }
    } catch {
        print("capture error: \(error)")
        if "\(error)".contains("-3801") { exitCode = 3 }
    }
    for s in streams { try? await s.stopCapture() }
    done.signal()
}
DispatchQueue.global().async {
    done.wait()
    Thread.sleep(forTimeInterval: 0.3)
    for (wid, dir, out) in jobs {
        out.lock.lock()
        let fr = out.frames.filter { !$0.isEmpty }
        let doc: [String: Any] = ["window_id": wid, "frame_size": out.size, "frames": fr,
                                  "status_counts": out.statuses]
        try? JSONSerialization.data(withJSONObject: doc).write(to: URL(fileURLWithPath: "\(dir)/timestamps.json"))
    }
    exit(exitCode)
}
dispatchMain()
