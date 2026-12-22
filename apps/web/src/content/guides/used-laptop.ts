// Checked on 2026-12-22 against Microsoft's pages:
// https://learn.microsoft.com/en-us/lifecycle/products/windows-11-home-and-pro (end dates: 24H2 in October 2026,
//   25H2 in October 2027; about two years for each version of Home and Pro)
// https://support.microsoft.com/en-us/windows/activation/activate-windows and /it-it/ (Activation page and status on
//   Windows 11 and Windows 10, "Stato di attivazione"; activated doesn't by itself mean genuine)
// https://support.microsoft.com/en-us/windows/experience/backup-recovery/reset-your-pc and /it-it/ (Reset PC,
//   Remove everything, Clean data, the BitLocker recovery key; "Reimposta PC", "Rimuovi tutto", "Pulisci dati")
// https://support.microsoft.com/en-us/accounts-billing/security/before-you-recycle-sell-or-gift-your-xbox-or-windows-pc
//   and /it-it/ (back up, reset, then remove the PC from the Microsoft account)
// https://support.microsoft.com/en-us/windows/experience/find-information-about-your-windows-device (Settings > System >
//   About: model, edition, version, installed RAM). The /it-it/ page refused a direct read; its names ("Informazioni
//   su", "Specifiche dispositivo", "Specifiche Windows") come from Microsoft's text as a search showed it.
// https://learn.microsoft.com/en-us/autopilot/registration-overview (a company's PC is registered online with Microsoft,
//   still recognised after a new drive, and removed by the organisation's administrator)
// https://support.microsoft.com/en-us/windows/experience/storage-filemanagement/what-to-do-about-a-critical-warning-for-a-storage-device
//   and /it-it/ (drive health, NVMe only)
// The battery report's sources are in battery-health.ts. The screen, keyboard and port checks are plain hands-on tests.
// Italian names not confirmed on a Microsoft page: Ripristino under Sistema, which the /it-it/ pages garble (the same name is
//   confirmed for Windows 10 in windows-11-ready.ts), and Blocco note.
// What Fettle shows follows crates/fettle-verdicts; the receipt's new lines are described, not quoted.
import type { Guide } from "../guides.ts";

const guide: Guide = {
  slug: "used-laptop",
  en: {
    title: "What should I check before buying a used laptop? — Fettle",
    description: "How to check a used Windows laptop before you pay: battery, drive, memory, Windows support and activation, screen and keyboard, and the reset before it changes hands.",
    summary: "What to look at with the seller, from the battery to the reset before it changes hands.",
    kicker: "Guide",
    h1: "What should I check before buying a used laptop?",
    intro: "A used laptop can look spotless and still have a tired battery or a worn drive. Windows can tell you most of it, if you check before you pay and before the seller resets it.",
    sections: [
      {
        h: "What to ask first",
        p: [
          "Ask for the exact model, how old it is, why it's being sold, and whether the original charger and a proof of purchase come with it. Ask the seller to bring it charged, with Windows running and an account you can both use for the checks.",
          "Ask too if it ever belonged to a company or a school. Those laptops can be registered online with the organisation, through a Microsoft service called Windows Autopilot, and a reset doesn't remove the registration. If Windows asks for a work or school account while it's being set up, that organisation has to release the laptop, so have the seller sort it out before you pay.",
        ],
      },
      {
        h: "Windows, memory and activation",
        p: [
          "Windows 10 has been out of normal support since October 2025, so a laptop that can't run Windows 11 is worth less. Windows 11 has end dates too: Microsoft supports each version of Home and Pro for about two years. Version 24H2 stopped in October 2026, and 25H2 goes on until October 2027. Moving to a newer version is free if the laptop meets the requirements.",
        ],
        steps: [
          "Open Settings > System > About. Compare the model, the processor and the installed RAM with the listing, and note the edition and version of Windows.",
          "Open Settings > System > Activation (on Windows 10, Settings > Update & Security > Activation). It should say that Windows is activated. If it isn't, you may have to buy a licence.",
          "Open Windows Update in Settings and check for updates. It should finish without an error.",
        ],
        link: { href: "/guides/windows-11-ready", label: "See also: Is my PC ready for Windows 11?" },
      },
      {
        h: "The battery",
        p: [
          "Every used battery has lost some of its charge; what matters is how much. Press the Windows key and R, type cmd and press Enter, then type powercfg /batteryreport and press Enter. Windows saves a report and shows where it is. Open it and compare FULL CHARGE CAPACITY with DESIGN CAPACITY: 30,000 mWh out of 50,000 mWh means the battery holds 60% of what it held when new.",
          "Then unplug the charger and carry on with the other checks on battery power. If the charge drops quickly or the laptop turns off, count the price of a new battery. If the case is bulging or the touchpad is lifting, the battery may be swollen: don't buy it as it is.",
        ],
        link: { href: "/guides/battery-health", label: "See also: How healthy is my laptop battery?" },
      },
      {
        h: "The drive",
        p: [
          "On Windows 11, open Settings > System > Storage > Advanced storage settings > Disks & volumes, select the disk and choose Properties. For an NVMe SSD, the kind most recent laptops use, it shows the estimated remaining life. Windows doesn't show this for SATA SSDs or hard drives.",
          "A worn drive can be replaced on many laptops, but on some the storage is soldered to the board. Look up the model before you decide.",
        ],
        link: { href: "/guides/disk-health", label: "See also: Is my SSD or hard drive wearing out?" },
      },
      {
        h: "Screen, keyboard and the rest",
        p: ["No program can judge these for you, so take your time and try each one."],
        steps: [
          "Fill the screen with a white picture, then a black one. Look for lines, stains, dead dots and uneven light, and move the lid to see if the picture flickers.",
          "Open Notepad and press every key once. Try the touchpad, with both clicks.",
          "Plug something into each port, and wiggle the charger's plug gently: charging shouldn't stop.",
          "Connect to Wi-Fi, play a sound, and open the Camera app.",
          "Right-click Start, choose Device Manager and look for yellow marks: each one is a device Windows has a problem with.",
        ],
        link: { href: "/guides/device-problems", label: "See also: What does the yellow mark in Device Manager mean?" },
      },
      {
        h: "The reset before it changes hands",
        p: [
          "When everything checks out, the seller should back up their files and reset the laptop, better still with you there. It protects their data, and you start with a clean Windows.",
          "Afterwards, turn it on and start setting it up yourself. If it asks for the previous owner's account or for an organisation's, stop there and settle it with the seller.",
        ],
        steps: [
          "Open Settings > System > Recovery and choose Reset PC. On Windows 10 it's Settings > Update & Security > Recovery > Reset this PC.",
          "Choose Remove everything and turn on Clean data, which makes the old files harder to recover. It can take a while, so keep the charger plugged in.",
          "Once the reset is done, the seller removes the laptop from their Microsoft account, at account.microsoft.com/devices.",
        ],
      },
      {
        h: "How Fettle shows it",
        p: [
          "Fettle puts the parts Windows knows about on one receipt: maker and model, battery, drives, memory, Windows and its updates, devices with a problem, and recent blue screens or sudden shutdowns. The portable version runs from a USB stick, so there's nothing to install on the seller's laptop. Ask before you run it.",
          "It can't see scratches, dead dots or a key that sticks, and it doesn't check activation. Some drives share their health only with an administrator, so for those you need the Deep check and the seller's permission.",
        ],
      },
    ],
  },
  it: {
    title: "Cosa controllare prima di comprare un portatile usato? — Fettle",
    description: "Come controllare un portatile Windows usato prima di pagarlo: batteria, disco, memoria, supporto e attivazione di Windows, schermo e tastiera, e il ripristino prima della consegna.",
    summary: "Cosa guardare insieme a chi vende, dalla batteria al ripristino prima della consegna.",
    kicker: "Guida",
    h1: "Cosa controllare prima di comprare un portatile usato?",
    intro: "Un portatile usato può sembrare perfetto e avere la batteria stanca o il disco consumato. Windows può dirti quasi tutto, se controlli prima di pagare e prima che chi vende lo ripristini.",
    sections: [
      {
        h: "Cosa chiedere per prima cosa",
        p: [
          "Chiedi il modello esatto, quanti anni ha, perché viene venduto e se ci sono il caricabatterie originale e una prova d'acquisto. Chiedi di portarlo carico, con Windows funzionante e un account che possiate usare insieme per i controlli.",
          "Chiedi anche se è mai stato di un'azienda o di una scuola. Quei portatili possono essere registrati online a nome dell'organizzazione, con un servizio Microsoft chiamato Windows Autopilot, e il ripristino non cancella la registrazione. Se durante la configurazione Windows chiede un account aziendale o dell'istituto di istruzione, è quell'organizzazione a dover liberare il portatile: fai risolvere la cosa a chi vende prima di pagare.",
        ],
      },
      {
        h: "Windows, memoria e attivazione",
        p: [
          "Windows 10 è fuori dal supporto normale da ottobre 2025, quindi un portatile che non può passare a Windows 11 vale meno. Anche Windows 11 ha le sue scadenze: Microsoft supporta ogni versione di Home e Pro per circa due anni. La 24H2 si è fermata a ottobre 2026, la 25H2 arriva a ottobre 2027. Passare a una versione più recente è gratis, se il portatile ha i requisiti.",
        ],
        steps: [
          "Apri Impostazioni > Sistema > Informazioni su. Confronta modello, processore e RAM installata con l'annuncio, e segnati edizione e versione di Windows.",
          "Apri Impostazioni > Sistema > Attivazione (su Windows 10, Impostazioni > Aggiornamento e sicurezza > Attivazione). Deve risultare che Windows è attivato. Se non lo è, potresti dover comprare una licenza.",
          "Apri Windows Update nelle Impostazioni e verifica se ci sono aggiornamenti. La ricerca deve finire senza errori.",
        ],
        link: { href: "/guides/windows-11-ready", label: "Leggi anche: Il mio PC è pronto per Windows 11?" },
      },
      {
        h: "La batteria",
        p: [
          "Ogni batteria usata ha perso un po' di carica; conta quanta. Premi il tasto Windows e R, scrivi cmd e premi Invio, poi scrivi powercfg /batteryreport e premi Invio. Windows salva un rapporto e ti mostra dove si trova. Aprilo e confronta la capacità a carica completa (FULL CHARGE CAPACITY) con quella di progetto (DESIGN CAPACITY): 30.000 mWh su 50.000 mWh vuol dire che la batteria tiene il 60% di quanto teneva da nuova.",
          "Poi stacca il caricabatterie e continua gli altri controlli a batteria. Se la carica scende in fretta o il portatile si spegne, metti in conto il prezzo di una batteria nuova. Se la scocca è gonfia o il touchpad si solleva, la batteria potrebbe essersi gonfiata: così com'è, non comprarlo.",
        ],
        link: { href: "/guides/battery-health", label: "Leggi anche: La batteria del mio portatile è in salute?" },
      },
      {
        h: "Il disco",
        p: [
          "Su Windows 11 apri Impostazioni > Sistema > Archiviazione > Impostazioni di archiviazione avanzate > Dischi e volumi, seleziona il disco e scegli Proprietà. Per un SSD NVMe, il tipo che usa la maggior parte dei portatili recenti, trovi la vita residua stimata. Per gli SSD SATA e i dischi rigidi Windows non la mostra.",
          "In molti portatili un disco consumato si può sostituire, ma in alcuni la memoria di archiviazione è saldata sulla scheda. Cerca il modello prima di decidere.",
        ],
        link: { href: "/guides/disk-health", label: "Leggi anche: Il mio SSD o disco rigido si sta consumando?" },
      },
      {
        h: "Schermo, tastiera e tutto il resto",
        p: ["Queste cose nessun programma può giudicarle al posto tuo: prenditi il tempo di provarle una per una."],
        steps: [
          "Riempi lo schermo con un'immagine bianca, poi con una nera. Cerca righe, macchie, puntini spenti e luce non uniforme, e muovi il coperchio per vedere se l'immagine sfarfalla.",
          "Apri Blocco note e premi ogni tasto una volta. Prova il touchpad, con entrambi i clic.",
          "Collega qualcosa a ogni porta e muovi piano lo spinotto del caricabatterie: la ricarica non deve interrompersi.",
          "Collegati al Wi-Fi, fai partire un suono e apri l'app Fotocamera.",
          "Fai clic destro su Start, scegli Gestione dispositivi e cerca i simboli gialli: ognuno è un dispositivo con cui Windows ha un problema.",
        ],
        link: { href: "/guides/device-problems", label: "Leggi anche: Cosa vuol dire il simbolo giallo in Gestione dispositivi?" },
      },
      {
        h: "Il ripristino prima della consegna",
        p: [
          "Se è tutto a posto, chi vende dovrebbe fare un backup dei propri file e ripristinare il portatile, meglio ancora se davanti a te. Così protegge i suoi dati, e tu parti con un Windows pulito.",
          "Dopo, accendilo e inizia tu la configurazione. Se chiede l'account del proprietario precedente o di un'organizzazione, fermati e chiarisci la cosa con chi vende.",
        ],
        steps: [
          "Apri Impostazioni > Sistema > Ripristino e scegli Reimposta PC. Su Windows 10 è Impostazioni > Aggiornamento e sicurezza > Ripristino > Reimposta il PC.",
          "Scegli Rimuovi tutto e attiva Pulisci dati, che rende più difficile recuperare i vecchi file. Può volerci un po', quindi lascia collegato il caricabatterie.",
          "Finito il ripristino, chi vende rimuove il portatile dal proprio account Microsoft, su account.microsoft.com/devices.",
        ],
      },
      {
        h: "Come lo mostra Fettle",
        p: [
          "Fettle mette su un solo scontrino le parti che Windows conosce: marca e modello, batteria, dischi, memoria, Windows e i suoi aggiornamenti, dispositivi con un problema, schermate blu e spegnimenti improvvisi recenti. La versione portatile si avvia da una chiavetta USB, quindi non c'è niente da installare sul portatile di chi vende. Chiedi prima di avviarla.",
          "Non può vedere graffi, puntini spenti o un tasto che si blocca, e non controlla l'attivazione. Alcuni dischi condividono il loro stato solo con un amministratore: per quelli servono il Controllo approfondito e il permesso di chi vende.",
        ],
      },
    ],
  },
};

export default guide;
