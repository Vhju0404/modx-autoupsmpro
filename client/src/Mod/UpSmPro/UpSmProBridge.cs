using System;
using System.Collections.Concurrent;
using System.IO;
using System.Net.Sockets;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Threading;
using Mod.Core;
using ModKit;

namespace Mod.UpSmPro
{
    /// <summary>
    /// Cầu nối TCP NDJSON NativeAOT-safe kết nối NroClient250 -> Go Socket Hub (:20308).
    /// Chữ ký phiên: SHA256("modx_upsmpro_v250:" + accountId)[:8] hex (khớp 100% Go store.ComputeSessionSig).
    /// </summary>
    public sealed class UpSmProBridge
    {
        private const int MaxQueue = 128;
        private readonly ConcurrentQueue<string> outbound = new ConcurrentQueue<string>();
        private readonly ConcurrentQueue<string> inbound = new ConcurrentQueue<string>();
        private volatile bool running;
        private Thread worker;

        public bool IsConnected { get; private set; }

        public static string ComputeSessionSig(string accountId)
        {
            byte[] hash = SHA256.HashData(Encoding.UTF8.GetBytes("modx_upsmpro_v250:" + (accountId ?? "")));
            var sb = new StringBuilder(16);
            for (int i = 0; i < 8; i++) sb.Append(hash[i].ToString("x2"));
            return sb.ToString();
        }

        public void Start()
        {
            if (running || ModConfig.IpcPort <= 0) return;
            running = true;
            worker = new Thread(WorkerLoop) { IsBackground = true, Name = "UpSmProBridge" };
            worker.Start();
        }

        public void Stop()
        {
            running = false;
            try { worker?.Join(300); } catch { }
            worker = null;
        }

        public void EnqueueRaw(string jsonLine)
        {
            if (!running || string.IsNullOrEmpty(jsonLine)) return;
            if (outbound.Count >= MaxQueue) outbound.TryDequeue(out _);
            outbound.Enqueue(jsonLine);
        }

        public bool TryDequeueInbound(out string line) => inbound.TryDequeue(out line);

        public void SendEvent(string kind, string message)
        {
            using var ms = new MemoryStream(256);
            using (var w = new Utf8JsonWriter(ms))
            {
                w.WriteStartObject();
                w.WriteString("type", "event");
                w.WriteString("account_id", ModConfig.AccountId ?? "");
                w.WritePropertyName("payload");
                w.WriteStartObject();
                w.WriteString("kind", kind ?? "info");
                w.WriteString("message", message ?? "");
                w.WriteEndObject();
                w.WriteEndObject();
            }
            EnqueueRaw(Encoding.UTF8.GetString(ms.ToArray()));
        }

        public void SendCaptcha(string reqId, byte[] pngBytes)
        {
            if (pngBytes == null || pngBytes.Length == 0 || pngBytes.Length > 65536) return;
            using var ms = new MemoryStream(pngBytes.Length * 2 + 160);
            using (var w = new Utf8JsonWriter(ms))
            {
                w.WriteStartObject();
                w.WriteString("type", "captcha");
                w.WriteString("account_id", ModConfig.AccountId ?? "");
                w.WritePropertyName("payload");
                w.WriteStartObject();
                w.WriteString("request_id", reqId ?? "");
                w.WriteString("image_b64", Convert.ToBase64String(pngBytes));
                w.WriteEndObject();
                w.WriteEndObject();
            }
            EnqueueRaw(Encoding.UTF8.GetString(ms.ToArray()));
        }

        public void SendTelemetry(Char me, UpSmProConfig cfg, UpSmProStats stats, string fsmState, string statusText, bool tdltActive, long nowMs)
        {
            bool inGame = GameOps.InGame && me != null;
            using var ms = new MemoryStream(2048);
            using (var w = new Utf8JsonWriter(ms))
            {
                w.WriteStartObject();
                w.WriteString("type", "telemetry");
                w.WriteString("account_id", ModConfig.AccountId ?? "");
                w.WritePropertyName("payload");
                w.WriteStartObject();
                w.WriteNumber("char_id", inGame ? me.charID : 0);
                w.WriteString("char_name", inGame ? (me.cName ?? "") : "");
                w.WriteNumber("gender", inGame ? me.cgender : 0);
                w.WriteNumber("map_id", inGame ? TileMap.mapID : -1);
                w.WriteString("map_name", inGame ? (TileMap.mapName ?? "") : "");
                w.WriteNumber("zone_id", inGame ? TileMap.zoneID : -1);
                w.WriteNumber("cx", inGame ? me.cx : 0);
                w.WriteNumber("cy", inGame ? me.cy : 0);
                w.WriteNumber("hp", inGame ? me.cHP : 0);
                w.WriteNumber("hp_full", inGame ? me.cHPFull : 0);
                w.WriteNumber("mp", inGame ? me.cMP : 0);
                w.WriteNumber("mp_full", inGame ? me.cMPFull : 0);
                w.WriteNumber("stamina", inGame ? me.cStamina : 0);
                w.WriteNumber("max_stamina", inGame ? me.cMaxStamina : 0);
                w.WriteNumber("power", inGame ? me.cPower : 0);
                w.WriteNumber("potential", inGame ? me.cTiemNang : 0);
                w.WriteNumber("gold", inGame ? me.xu : 0);
                w.WriteNumber("gold_bars", inGame ? GameOps.CountItemByTemplate(UpSmProConfig.ItemGoldBar) : 0);
                w.WriteNumber("gems", inGame ? (me.luong + me.luongKhoa) : 0);
                w.WriteNumber("bag_free", inGame ? GameOps.FreeBagSlots() : 0);
                w.WriteNumber("bag_max", inGame && me.arrItemBag != null ? me.arrItemBag.Length : 0);
                w.WriteBoolean("tdlt_active", tdltActive);
                w.WriteString("fsm_state", fsmState ?? "");
                w.WriteString("status_text", statusText ?? "");
                w.WriteBoolean("paused", ModConfig.Paused);
                w.WriteBoolean("black_screen", EcoRender.IsBlackout);
                w.WriteString("eco_mode", EcoRender.Mode.ToString().ToLowerInvariant());

                w.WritePropertyName("stats");
                stats.WriteJson(w, nowMs, cfg.TargetPower, cfg.TargetGold);

                w.WritePropertyName("learned_skills");
                w.WriteStartArray();
                if (inGame && me.vSkill != null)
                {
                    for (int i = 0; i < me.vSkill.size(); i++)
                    {
                        if (me.vSkill.elementAt(i) is not Skill s || s.template == null) continue;
                        w.WriteStartObject();
                        w.WriteNumber("id", s.template.id);
                        w.WriteString("name", s.template.name ?? $"Skill {s.template.id}");
                        w.WriteNumber("slot", i + 1);
                        w.WriteNumber("point", s.point);
                        w.WriteNumber("type", s.template.type);
                        w.WriteNumber("cooldown", s.coolDown);
                        w.WriteEndObject();
                    }
                }
                w.WriteEndArray();
                w.WriteEndObject();
                w.WriteEndObject();
            }
            EnqueueRaw(Encoding.UTF8.GetString(ms.ToArray()));
        }

        private string BuildHelloJson()
        {
            using var ms = new MemoryStream(256);
            using (var w = new Utf8JsonWriter(ms))
            {
                w.WriteStartObject();
                w.WriteString("type", "hello");
                w.WriteString("account_id", ModConfig.AccountId ?? "");
                w.WriteString("username", ModConfig.Username ?? "");
                w.WriteNumber("pid", Environment.ProcessId);
                w.WriteString("sig", ComputeSessionSig(ModConfig.AccountId));
                w.WriteEndObject();
            }
            return Encoding.UTF8.GetString(ms.ToArray());
        }

        private void WorkerLoop()
        {
            while (running)
            {
                TcpClient client = null;
                try
                {
                    client = new TcpClient();
                    client.NoDelay = true;
                    client.Connect("127.0.0.1", ModConfig.IpcPort);
                    IsConnected = true;

                    using var ns = client.GetStream();
                    using var sr = new StreamReader(ns, Encoding.UTF8, false, 4096, true);
                    using var sw = new StreamWriter(ns, new UTF8Encoding(false), 4096, true) { AutoFlush = true };

                    sw.WriteLine(BuildHelloJson());

                    var readerThread = new Thread(() =>
                    {
                        try
                        {
                            while (running && client.Connected)
                            {
                                string line = ModIpc.ReadBoundedLine(sr, 65536, out bool eof);
                                if (eof) break;
                                if (!string.IsNullOrEmpty(line))
                                {
                                    if (inbound.Count >= MaxQueue) inbound.TryDequeue(out _);
                                    inbound.Enqueue(line);
                                }
                            }
                        }
                        catch { }
                    }) { IsBackground = true };
                    readerThread.Start();

                    while (running && client.Connected && readerThread.IsAlive)
                    {
                        bool sent = false;
                        while (outbound.TryDequeue(out string msg))
                        {
                            sw.WriteLine(msg);
                            sent = true;
                        }
                        if (!sent) Thread.Sleep(25);
                    }
                }
                catch { }
                finally
                {
                    IsConnected = false;
                    try { client?.Close(); } catch { }
                }
                if (running) Thread.Sleep(1200);
            }
        }
    }
}
