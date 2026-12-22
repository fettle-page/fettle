// Checked on 2026-12-22 against Microsoft's pages:
// https://support.microsoft.com/en-us/windows/experience/performance-optimization/troubleshooting-windows-unexpected-restarts-and-stop-code-errors
//   and /it-it/ (the message, blue or black, stop codes, one restart is usually enough, and the basic steps: new
//   hardware, safe mode, Device Manager, 10% to 15% free space, updates, System Restore)
// https://learn.microsoft.com/en-us/troubleshoot/windows-client/performance/stop-code-error-troubleshooting (70% of the
//   crashes Microsoft analysed come from other companies' drivers, 10% from hardware)
// https://learn.microsoft.com/en-us/troubleshoot/windows-client/performance/event-id-41-restart and /it-it/ (event 41, its
//   BugcheckCode and when it's zero, power loss, holding the power button, power supply, overclocking, heat, memory)
// https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/perfmon and /it-it/ (perfmon /rel opens
//   Reliability Monitor, on Windows 10 and 11)
// https://learn.microsoft.com/en-us/sql/relational-databases/performance/view-the-windows-application-log-windows-10
//   and /it-it/ (opening Event Viewer, Windows Logs; "Visualizzatore eventi", "Registri di Windows")
// https://support.microsoft.com/en-us/windows/hardware/drivers/update-drivers-through-device-manager-in-windows and /it-it/
//   (Roll Back Driver, "Ripristina driver")
// https://support.microsoft.com/en-us/windows/experience/startup-boot/windows-startup-settings and /it-it/ (safe mode)
// https://support.microsoft.com/en-us/windows/experience/performance-optimization/how-to-fix-error-0xa-irql-not-less-or-equal
//   (mdsched, administrator account, the result shown after signing in), read as a search showed it: the page refused a
//   direct read.
// "Critical events", "Windows was not properly shut down", "Restart now and check for problems (recommended)" and the
//   text of event 41 were read from the files of an English Windows 11.
// Italian names not confirmed on a Microsoft article: "Eventi critici" and "Arresto non corretto di Windows" (only in a
//   Microsoft Q&A post), Sistema under Registri di Windows (same), and the Dettagli tab. Microsoft's Italian pages
//   translate the memory test's button in two ways, so the guide doesn't quote it.
// What Fettle shows follows crates/fettle-verdicts; the receipt's new lines are described, not quoted.
import type { Guide } from "../guides.ts";

const guide: Guide = {
  slug: "blue-screens",
  en: {
    title: "Why does my PC show a blue screen or turn off by itself? — Fettle",
    description: "What a blue screen or a sudden shutdown means on a Windows PC, how to look it up in Reliability Monitor and Event Viewer, and what to do, in order.",
    summary: "What a blue screen or a sudden shutdown means, where Windows writes it down, and what to do in what order.",
    kicker: "Guide",
    h1: "Why does my PC show a blue screen or turn off by itself?",
    intro: "One blue screen is rarely a reason to worry: Microsoft says that in most cases the restart is all it takes. If it keeps happening, Windows has written down when, and often why.",
    sections: [
      {
        h: "What a blue screen means",
        p: [
          "When Windows meets a problem it can't safely work around, it stops, shows a message like \"Your device ran into a problem and needs to restart\" and starts again. On recent versions of Windows 11 the screen can be black instead of blue. Near the bottom there's a stop code, such as MEMORY_MANAGEMENT. Take a photo of it if you can.",
          "The cause is usually a driver, the software that lets Windows talk to a piece of hardware. Microsoft puts about 70% of the crashes it has analysed down to drivers made by other companies, and about 10% to the hardware itself.",
        ],
      },
      {
        h: "When it turns off with no message",
        p: [
          "If the PC goes dark all at once, Windows had no time to write down a reason. The power may have gone, the battery may have run out, the PC may have overheated, or the power supply may be struggling.",
          "In Windows' records a power cut, or holding down the power button, will look the same as a sudden shutdown. So before you look for a fault, think back: did the lights go out that day, or did you hold the button because the PC was stuck?",
        ],
      },
      {
        h: "Check it with Windows' own tools",
        p: ["Start with Reliability Monitor, which shows a calendar of what went wrong. Event Viewer has more detail. It also lists plenty of warnings that don't matter, so look only for the entry below."],
        steps: [
          "Press the Windows key and R together, type perfmon /rel and press Enter. Reliability Monitor opens.",
          "Select a day with a red mark and look under Critical events. \"Windows was not properly shut down\" means the PC stopped without closing Windows first.",
          "For more detail, search for Event Viewer from Start and open it. Choose Windows Logs > System and look for entries with the source Kernel-Power and event ID 41, around the time it happened.",
          "Open one and look at BugcheckCode in the Details tab. A number other than 0 means a blue screen, except 456, which some PCs record when the power button is held down. A 0 means Windows recorded no code: often the power went, or the PC was stuck.",
        ],
      },
      {
        h: "What to do, in this order",
        p: ["Go one step at a time and use the PC for a few days in between. If you change everything at once, you won't know what helped."],
        steps: [
          "Back up anything important first, to an external drive or to the cloud.",
          "Undo the last change. If you've just added a device or a memory stick, turn the PC off and take it out. If a driver was just updated, right-click the device in Device Manager and choose Properties > Driver > Roll Back Driver.",
          "Install the updates in Settings > Windows Update (on Windows 10, Settings > Update & Security > Windows Update), then restart.",
          "Look for yellow marks in Device Manager, and sort those devices out.",
          "Check the free space on drive C:. Microsoft suggests keeping 10% to 15% free.",
          "Test the memory: press the Windows key and R, type mdsched and press Enter. Save your work first, because the PC restarts for the test. The result appears after you sign in again. It needs an administrator account.",
          "Check heat and power: clear the dust from the vents, and try another wall socket. If the PC is overclocked, go back to its normal speeds.",
        ],
        link: { href: "/guides/device-problems", label: "See also: What does the yellow mark in Device Manager mean?" },
      },
      {
        h: "If Windows won't stay on",
        p: [
          "Safe mode starts Windows with only the basic drivers. From Windows' recovery screen, choose Troubleshoot > Advanced options > Startup Settings > Restart, then Enable Safe Mode. Windows may ask for your BitLocker recovery key. If the PC is stable there, a driver or a program is the likely cause.",
          "If a restore point from before the trouble exists, System Restore takes Windows' files and settings back to it and leaves your own files alone.",
          "If the memory test finds errors, or the PC turns off even in safe mode, a part probably needs replacing. Give a technician the stop code and the dates: they save a lot of guesswork.",
        ],
      },
      {
        h: "How Fettle shows it",
        p: [
          "Fettle reads the same records and counts the blue screens and sudden shutdowns of the last 30 days, or of as many days as Windows still has on record. The receipt says how many there were and when the last one was. One alone is only a note; from two, the receipt suggests keeping an eye on it and says what to do next.",
          "It can't tell a power cut from a fault either, so it says so. Fettle doesn't repair drivers or change any setting, and it needs no administrator rights for this.",
        ],
      },
    ],
  },
  it: {
    title: "Perché il PC mostra una schermata blu o si spegne da solo? — Fettle",
    description: "Cosa vuol dire una schermata blu o uno spegnimento improvviso su un PC Windows, come ritrovarlo in Monitoraggio affidabilità e Visualizzatore eventi, e cosa fare, in ordine.",
    summary: "Cosa vuol dire una schermata blu o uno spegnimento improvviso, dove lo annota Windows e cosa fare, in ordine.",
    kicker: "Guida",
    h1: "Perché il PC mostra una schermata blu o si spegne da solo?",
    intro: "Una schermata blu isolata di rado è un motivo per preoccuparsi: secondo Microsoft, nella maggior parte dei casi basta il riavvio. Se continua a succedere, Windows ha annotato quando, e spesso anche perché.",
    sections: [
      {
        h: "Cosa vuol dire una schermata blu",
        p: [
          "Quando Windows incontra un problema che non può aggirare in sicurezza si ferma, mostra un messaggio come \"Il dispositivo ha riscontrato un problema e deve essere riavviato\" e riparte. Nelle versioni recenti di Windows 11 la schermata può essere nera invece che blu. In basso c'è un codice di arresto, per esempio MEMORY_MANAGEMENT. Se riesci, fotografalo.",
          "Di solito la causa è un driver, il software che permette a Windows di comunicare con un componente. Secondo Microsoft, circa il 70% dei blocchi che ha analizzato dipende da driver di altre aziende, e circa il 10% dall'hardware.",
        ],
      },
      {
        h: "Quando si spegne senza nessun messaggio",
        p: [
          "Se il PC si spegne di colpo, Windows non ha avuto il tempo di annotare un motivo. Può essere mancata la corrente, può essersi scaricata la batteria, il PC può essersi surriscaldato, oppure l'alimentatore fatica.",
          "Nei registri di Windows una mancanza di corrente, o il pulsante di accensione tenuto premuto, risultano uguali a uno spegnimento improvviso. Quindi, prima di cercare un guasto, ripensaci: quel giorno è andata via la luce, o hai tenuto premuto il pulsante perché il PC era bloccato?",
        ],
      },
      {
        h: "Controlla con gli strumenti di Windows",
        p: ["Parti da Monitoraggio affidabilità, che mostra un calendario di ciò che è andato storto. Il Visualizzatore eventi ha più dettagli. Elenca anche molti avvisi che non contano, quindi cerca solo la voce indicata qui sotto."],
        steps: [
          "Premi insieme il tasto Windows e R, scrivi perfmon /rel e premi Invio. Si apre Monitoraggio affidabilità.",
          "Seleziona un giorno con un simbolo rosso e guarda tra gli eventi critici. \"Arresto non corretto di Windows\" vuol dire che il PC si è fermato senza prima chiudere Windows.",
          "Per saperne di più, cerca Visualizzatore eventi da Start e aprilo. Scegli Registri di Windows > Sistema e cerca le voci con origine Kernel-Power e ID evento 41, intorno all'ora in cui è successo.",
          "Aprine una e guarda BugcheckCode nella scheda Dettagli. Un numero diverso da 0 vuol dire schermata blu, tranne 456, che alcuni PC registrano quando si tiene premuto il pulsante di accensione. Uno 0 vuol dire che Windows non ha registrato nessun codice: spesso è mancata la corrente, o il PC era bloccato.",
        ],
      },
      {
        h: "Cosa fare, in quest'ordine",
        p: ["Fai un passo alla volta e tra uno e l'altro usa il PC per qualche giorno. Se cambi tutto insieme, non saprai cosa è servito."],
        steps: [
          "Per prima cosa fai un backup dei file importanti, su un disco esterno o nel cloud.",
          "Annulla l'ultima modifica. Se hai appena aggiunto un dispositivo o un banco di memoria, spegni il PC e toglilo. Se un driver è stato appena aggiornato, in Gestione dispositivi fai clic destro sul dispositivo e scegli Proprietà > Driver > Ripristina driver.",
          "Installa gli aggiornamenti da Impostazioni > Windows Update (su Windows 10, Impostazioni > Aggiornamento e sicurezza > Windows Update), poi riavvia.",
          "Cerca i simboli gialli in Gestione dispositivi e sistema quei dispositivi.",
          "Controlla lo spazio libero sull'unità C:. Microsoft consiglia di tenerne libero dal 10% al 15%.",
          "Controlla la memoria: premi il tasto Windows e R, scrivi mdsched e premi Invio. Prima salva il lavoro, perché il PC si riavvia per fare il test. Il risultato compare dopo che hai effettuato di nuovo l'accesso. Serve un account amministratore.",
          "Controlla calore e corrente: togli la polvere dalle prese d'aria e prova un'altra presa a muro. Se il PC è in overclock, torna alle velocità normali.",
        ],
        link: { href: "/guides/device-problems", label: "Leggi anche: Cosa vuol dire il simbolo giallo in Gestione dispositivi?" },
      },
      {
        h: "Se Windows non resta acceso",
        p: [
          "La modalità provvisoria avvia Windows solo con i driver di base. Dalla schermata di ripristino di Windows scegli Risoluzione dei problemi > Opzioni avanzate > Impostazioni di avvio > Riavvia, poi Abilita modalità provvisoria. Windows può chiederti la chiave di ripristino di BitLocker. Se lì il PC è stabile, la causa probabile è un driver o un programma.",
          "Se esiste un punto di ripristino precedente ai problemi, Ripristino configurazione di sistema riporta a quel momento i file e le impostazioni di Windows, senza toccare i tuoi file.",
          "Se il test della memoria trova errori, o il PC si spegne anche in modalità provvisoria, probabilmente c'è un componente da sostituire. Dai a un tecnico il codice di arresto e le date: gli evitano molti tentativi.",
        ],
      },
      {
        h: "Come lo mostra Fettle",
        p: [
          "Fettle legge gli stessi registri e conta le schermate blu e gli spegnimenti improvvisi degli ultimi 30 giorni, o dei giorni che Windows ha ancora in memoria, se sono meno. Lo scontrino dice quanti sono stati e quando è successo l'ultima volta. Se è uno solo, è una semplice nota; da due in su, lo scontrino consiglia di tenerlo d'occhio e dice cosa fare.",
          "Neanche Fettle può distinguere una mancanza di corrente da un guasto, e lo dice. Non ripara driver e non cambia nessuna impostazione, e per questo controllo non servono permessi di amministratore.",
        ],
      },
    ],
  },
};

export default guide;
