// ferrocast-calendar: native EventKit calendar backend for Ferrocast's My Schedule and Next Event
// widgets (see crates/core/src/calendar.rs for the JSON protocol).
//
// One JSON object on stdin, one JSON object on stdout:
//   {"cmd":"status"}
//     -> {"status":"authorized|denied|restricted|not_determined|unavailable|error"}
//   {"cmd":"events","days":7}
//     -> {"status":"...","events":[{"id","title","start","end","all_day", ...}]}
// Status never requests access. Events only request access when the status is notDetermined.
// Only the fields needed by the widgets leave this process: never notes, attendees or unrelated
// calendar metadata. Output is bounded to MAX_EVENTS for at most MAX_DAYS days.
// Exit codes: 0 answered, 1 error.

import EventKit
import Foundation

let MAX_EVENTS = 100
let MAX_DAYS = 7
let REQUEST_TIMEOUT_SECONDS: TimeInterval = 55

func reply(_ object: [String: Any], code: Int32 = 0) -> Never {
  let data = (try? JSONSerialization.data(withJSONObject: object, options: [.withoutEscapingSlashes])) ?? Data("{\"status\":\"error\",\"error\":\"encode\"}".utf8)
  FileHandle.standardOutput.write(data)
  FileHandle.standardOutput.write(Data("\n".utf8))
  exit(code)
}

func fail(_ message: String, code: Int32 = 1) -> Never {
  reply(["status": "error", "error": message], code: code)
}

func eventKitAvailable() -> Bool {
  NSClassFromString("EKEventStore") != nil
}

func accessName(_ status: EKAuthorizationStatus) -> String {
  if #available(macOS 14.0, *) {
    switch status {
    case .notDetermined: return "not_determined"
    case .restricted: return "restricted"
    case .denied: return "denied"
    case .fullAccess: return "authorized"
    case .writeOnly: return "denied"
    @unknown default: return "error"
    }
  }
  // Older SDKs: .notDetermined=0, .restricted=1, .denied=2, .authorized=3.
  switch status.rawValue {
  case EKAuthorizationStatus.notDetermined.rawValue: return "not_determined"
  case EKAuthorizationStatus.restricted.rawValue: return "restricted"
  case EKAuthorizationStatus.denied.rawValue: return "denied"
  case 3: return "authorized"
  default: return "error"
  }
}

func safeMeetingURL(_ url: URL?) -> String? {
  guard let url else { return nil }
  guard let scheme = url.scheme?.lowercased(), scheme == "http" || scheme == "https" else { return nil }
  guard let host = url.host, !host.isEmpty else { return nil }
  let raw = url.absoluteString
  if raw.isEmpty || raw.rangeOfCharacter(from: .whitespacesAndNewlines) != nil { return nil }
  if raw.unicodeScalars.contains(where: { CharacterSet.controlCharacters.contains($0) }) { return nil }
  if raw.contains("\\") { return nil }
  return raw
}

func eventObject(_ event: EKEvent) -> [String: Any]? {
  guard let id = event.eventIdentifier?.trimmingCharacters(in: .whitespacesAndNewlines), !id.isEmpty else { return nil }
  guard let start = event.startDate, let end = event.endDate, end >= start else { return nil }
  var object: [String: Any] = [
    "id": id,
    "title": (event.title ?? "").trimmingCharacters(in: .whitespacesAndNewlines),
    "start": Int(start.timeIntervalSince1970.rounded(.down)),
    "end": Int(end.timeIntervalSince1970.rounded(.down)),
    "all_day": event.isAllDay,
  ]
  if let location = event.location?.trimmingCharacters(in: .whitespacesAndNewlines), !location.isEmpty {
    object["location"] = location
  }
  if let meetingURL = safeMeetingURL(event.url) {
    object["meeting_url"] = meetingURL
  }
  if let calendar = event.calendar?.title.trimmingCharacters(in: .whitespacesAndNewlines), !calendar.isEmpty {
    object["calendar"] = calendar
  }
  return object
}

func requestEventsAccess(_ store: EKEventStore) -> Never {
  final class WaitState {
    var finished = false
  }
  let state = WaitState()
  if #available(macOS 14.0, *) {
    store.requestFullAccessToEvents { _, _ in state.finished = true }
  } else {
    store.requestAccess(to: .event) { _, _ in state.finished = true }
  }
  let deadline = Date().addingTimeInterval(REQUEST_TIMEOUT_SECONDS)
  while !state.finished && Date() < deadline {
    RunLoop.current.run(mode: .default, before: Date().addingTimeInterval(0.05))
  }
  if !state.finished {
    fail("calendar access request timed out")
  }
  let status = EKEventStore.authorizationStatus(for: .event)
  reply(["status": accessName(status), "events": []])
}

func normalizedDays(_ request: [String: Any]) -> Int {
  let raw = (request["days"] as? NSNumber)?.intValue ?? MAX_DAYS
  return min(max(raw, 1), MAX_DAYS)
}

let input = FileHandle.standardInput.readDataToEndOfFile()
guard let request = (try? JSONSerialization.jsonObject(with: input)) as? [String: Any],
  let cmd = request["cmd"] as? String
else {
  fail("bad request")
}
switch cmd {
case "status":
  guard eventKitAvailable() else { reply(["status": "unavailable"]) }
  reply(["status": accessName(EKEventStore.authorizationStatus(for: .event))])
case "events":
  guard eventKitAvailable() else { reply(["status": "unavailable", "events": []]) }
  let store = EKEventStore()
  if EKEventStore.authorizationStatus(for: .event) == .notDetermined {
    requestEventsAccess(store)
  }
  let status = accessName(EKEventStore.authorizationStatus(for: .event))
  guard status == "authorized" else {
    reply(["status": status, "events": []])
  }
  let now = Date()
  let end = now.addingTimeInterval(TimeInterval(normalizedDays(request)) * 86_400)
  let predicate = store.predicateForEvents(withStart: now, end: end, calendars: nil)
  let sorted = store.events(matching: predicate).sorted { a, b in
    let left = a.startDate ?? Date.distantFuture
    let right = b.startDate ?? Date.distantFuture
    if left != right { return left < right }
    let leftEnd = a.endDate ?? Date.distantFuture
    let rightEnd = b.endDate ?? Date.distantFuture
    if leftEnd != rightEnd { return leftEnd < rightEnd }
    return (a.eventIdentifier ?? "") < (b.eventIdentifier ?? "")
  }
  var events: [[String: Any]] = []
  for event in sorted {
    if events.count >= MAX_EVENTS { break }
    if let object = eventObject(event) {
      events.append(object)
    }
  }
  reply(["status": "authorized", "events": events])
default:
  fail("unknown command")
}
