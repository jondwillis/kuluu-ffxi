// ScreenCaptureKit window recorder used by scripts/capture_windows.py.
// Usage: capture_windows_sck <fps> <seconds> <scale> <jpegQuality> <windowID>=<outDir>...
// One process records all windows (concurrent helper processes hang in SCShareableContent).
// Writes outDir/fNNNNNN.jpg and outDir/timestamps.json. Stops on timeout, SIGINT, or SIGTERM.
import Foundation
import ScreenCaptureKit
import CoreImage
import CoreMedia
import ImageIO

final class Out: NSObject, SCStreamOutput {
    let dir: String, scale: Double, quality: Double
    var frames: [[String: Any]] = []
    var size = [0, 0]
    let ctx = CIContext()
    let lock = NSLock()
    init(dir: String, scale: Double, quality: Double) { self.dir = dir; self.scale = scale; self.quality = quality }
    func stream(_ s: SCStream, didOutputSampleBuffer sb: CMSampleBuffer, of t: SCStreamOutputType) {
        guard t == .screen,
              let arr = CMSampleBufferGetSampleAttachmentsArray(sb, createIfNecessary: false) as? [[SCStreamFrameInfo: Any]],
              let st = arr.first?[.status] as? Int, st == SCFrameStatus.complete.rawValue,
              let pb = CMSampleBufferGetImageBuffer(sb) else { return }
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
    } catch { print("capture error: \(error)") }
    for s in streams { try? await s.stopCapture() }
    done.signal()
}
DispatchQueue.global().async {
    done.wait()
    Thread.sleep(forTimeInterval: 0.3)
    for (wid, dir, out) in jobs {
        out.lock.lock()
        let fr = out.frames.filter { !$0.isEmpty }
        let doc: [String: Any] = ["window_id": wid, "frame_size": out.size, "frames": fr]
        try? JSONSerialization.data(withJSONObject: doc).write(to: URL(fileURLWithPath: "\(dir)/timestamps.json"))
    }
    exit(0)
}
dispatchMain()
