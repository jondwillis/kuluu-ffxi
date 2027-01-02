// ScreenCaptureKit window recorder used by scripts/capture_windows.py.
// Usage: capture_windows_sck <fps> <seconds> <scale> <jpegQuality> <windowID>=<outDir>... [audio=<outDir>]
// One process records all windows (concurrent helper processes hang in SCShareableContent).
// audio=<outDir> also records the system output mix to audio.wav (PCM16 stereo 48 kHz) and audio timestamps.
// Usage: capture_windows_sck --list   prints a JSON array of windows (id, pid, owner, title, onscreen, w, h).
// Usage: capture_windows_sck --wm     prints the on-screen Dock and WindowManager windows (owner, layer, w, h).
// Writes outDir/fNNNNNN.jpg and outDir/timestamps.json, which counts the sample buffers per SCFrameStatus. Stops on timeout, SIGINT, or SIGTERM.
import Foundation
import ScreenCaptureKit
import CoreImage
import CoreMedia
import ImageIO
import AVFoundation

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

// System output mix from a display stream. ScreenCaptureKit delivers float32 non-interleaved buffers;
// AudioOut writes them as PCM16 stereo 48 kHz and keeps each buffer's presentation time on the same
// host-uptime clock as the window frame t_mono, so a sample offset maps to a frame stamp.
final class AudioOut: NSObject, SCStreamOutput {
    let dir: String
    var file: FileHandle?
    var frames = 0
    var buffers: [[String: Any]] = []
    let sampleRate = 48000
    let channels = 2
    let lock = NSLock()
    init(dir: String) {
        self.dir = dir
        super.init()
        try? FileManager.default.createDirectory(atPath: dir, withIntermediateDirectories: true)
        let path = "\(dir)/audio.wav"
        FileManager.default.createFile(atPath: path, contents: nil)
        file = FileHandle(forWritingAtPath: path)
        file?.write(Data(repeating: 0, count: 44))
    }
    func stream(_ s: SCStream, didOutputSampleBuffer sb: CMSampleBuffer, of t: SCStreamOutputType) {
        guard t == .audio, sb.isValid, CMSampleBufferGetNumSamples(sb) > 0,
              let fd = CMSampleBufferGetFormatDescription(sb),
              let asbdPtr = CMAudioFormatDescriptionGetStreamBasicDescription(fd) else { return }
        let asbd = asbdPtr.pointee
        guard asbd.mFormatFlags & kAudioFormatFlagIsFloat != 0 else { return }
        let recvMono = ProcessInfo.processInfo.systemUptime
        let recvWall = Date().timeIntervalSince1970
        let pts = CMTimeGetSeconds(CMSampleBufferGetPresentationTimeStamp(sb))
        var blockBuffer: CMBlockBuffer?
        var needed = 0
        _ = CMSampleBufferGetAudioBufferListWithRetainedBlockBuffer(
            sb, bufferListSizeNeededOut: &needed, bufferListOut: nil, bufferListSize: 0,
            blockBufferAllocator: nil, blockBufferMemoryAllocator: nil, flags: 0, blockBufferOut: nil)
        let size = max(needed, MemoryLayout<AudioBufferList>.size + MemoryLayout<AudioBuffer>.size)
        let raw = UnsafeMutableRawPointer.allocate(byteCount: size, alignment: 16)
        defer { raw.deallocate() }
        let st = CMSampleBufferGetAudioBufferListWithRetainedBlockBuffer(
            sb, bufferListSizeNeededOut: nil, bufferListOut: raw.assumingMemoryBound(to: AudioBufferList.self),
            bufferListSize: size, blockBufferAllocator: nil, blockBufferMemoryAllocator: nil,
            flags: 0, blockBufferOut: &blockBuffer)
        guard st == noErr else { return }
        let abl = UnsafeMutableAudioBufferListPointer(raw.assumingMemoryBound(to: AudioBufferList.self))
        var pcm = Data(capacity: Int(CMSampleBufferGetNumSamples(sb)) * 4)
        func append(_ v: Float32) {
            let c = max(-1.0, min(1.0, v))
            var s = Int16(c * 32767.0).littleEndian
            withUnsafeBytes(of: &s) { pcm.append(contentsOf: $0) }
        }
        if abl.count >= 2 {
            let l = abl[0].mData!.assumingMemoryBound(to: Float32.self)
            let r = abl[1].mData!.assumingMemoryBound(to: Float32.self)
            let count = min(Int(abl[0].mDataByteSize) / 4, Int(abl[1].mDataByteSize) / 4)
            for i in 0..<count { append(l[i]); append(r[i]) }
        } else if abl.count == 1 {
            let p = abl[0].mData!.assumingMemoryBound(to: Float32.self)
            for i in 0..<(Int(abl[0].mDataByteSize) / 4) { append(p[i]) }
        }
        let samples = pcm.count / (2 * channels)
        lock.lock()
        buffers.append(["sample_offset": frames, "samples": samples, "t_mono": pts,
                        "t_recv_mono": recvMono, "t_recv_wall": recvWall])
        frames += samples
        file?.write(pcm)
        lock.unlock()
    }
    func finish() -> [String: Any] {
        lock.lock()
        defer { lock.unlock() }
        let dataBytes = frames * 2 * channels
        var hdr = Data()
        func u32(_ v: UInt32) { var x = v.littleEndian; withUnsafeBytes(of: &x) { hdr.append(contentsOf: $0) } }
        func u16(_ v: UInt16) { var x = v.littleEndian; withUnsafeBytes(of: &x) { hdr.append(contentsOf: $0) } }
        hdr.append("RIFF".data(using: .ascii)!); u32(UInt32(36 + dataBytes)); hdr.append("WAVE".data(using: .ascii)!)
        hdr.append("fmt ".data(using: .ascii)!); u32(16); u16(1); u16(UInt16(channels))
        u32(UInt32(sampleRate)); u32(UInt32(sampleRate * channels * 2)); u16(UInt16(channels * 2)); u16(16)
        hdr.append("data".data(using: .ascii)!); u32(UInt32(dataBytes))
        file?.seek(toFileOffset: 0); file?.write(hdr); file?.closeFile()
        let doc: [String: Any] = ["sample_rate": sampleRate, "channels": channels, "bits": 16,
                                  "frames": frames, "buffers": buffers]
        try? JSONSerialization.data(withJSONObject: doc).write(to: URL(fileURLWithPath: "\(dir)/timestamps.json"))
        return doc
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
var audio: AudioOut? = nil
for t in a[5...] {
    let p = t.split(separator: "=", maxSplits: 1).map(String.init)
    if p.count == 2 && p[0] == "audio" {
        audio = AudioOut(dir: p[1])
        continue
    }
    guard p.count == 2, let wid = UInt32(p[0]) else { print("bad target \(t)"); exit(64) }
    try? FileManager.default.createDirectory(atPath: p[1], withIntermediateDirectories: true)
    jobs.append((wid, p[1], Out(dir: p[1], scale: scale, quality: quality)))
}
guard !jobs.isEmpty || audio != nil else { print("no targets"); exit(64) }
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
            // Without this the buffer holds the display's values (Display P3), so greens read 10% low in blue.
            cfg.colorSpaceName = CGColorSpace.sRGB
            let s = SCStream(filter: SCContentFilter(desktopIndependentWindow: w), configuration: cfg, delegate: nil)
            try s.addStreamOutput(out, type: .screen, sampleHandlerQueue: DispatchQueue(label: "frames-\(wid)", attributes: .concurrent))
            streams.append(s)
        }
        if let aout = audio {
            guard let display = c.displays.first else { print("no display for audio"); exit(2) }
            let cfg = SCStreamConfiguration()
            cfg.width = 64; cfg.height = 64
            cfg.capturesAudio = true
            cfg.sampleRate = 48000; cfg.channelCount = 2
            cfg.excludesCurrentProcessAudio = true
            cfg.minimumFrameInterval = CMTime(value: 1, timescale: 5)
            cfg.queueDepth = 12
            let s = SCStream(filter: SCContentFilter(display: display, excludingWindows: []), configuration: cfg, delegate: nil)
            try s.addStreamOutput(aout, type: .audio, sampleHandlerQueue: DispatchQueue(label: "audio"))
            try s.addStreamOutput(aout, type: .screen, sampleHandlerQueue: DispatchQueue(label: "audio-screen"))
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
    if let aout = audio {
        let doc = aout.finish()
        if (doc["frames"] as? Int ?? 0) == 0 {
            print("audio capture delivered no buffers")
            exitCode = 4
        }
    }
    exit(exitCode)
}
dispatchMain()
