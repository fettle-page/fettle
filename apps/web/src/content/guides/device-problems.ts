// Checked on 2026-12-22 against Microsoft's pages:
// https://support.microsoft.com/en-us/windows/hardware/drivers/error-codes-in-device-manager-in-windows and /it-it/ (where
//   the code is, and codes 10, 14, 22, 28 and 43 with their causes and fixes; "Abilita dispositivo")
// https://learn.microsoft.com/en-us/windows-hardware/drivers/install/using-device-manager (the yellow exclamation point,
//   the General tab) and .../cm-prob-failed-post-start and .../cm-prob-disabled (codes 43 and 22)
// https://support.microsoft.com/en-us/windows/experience/open-device-manager and /it-it/ (yellow triangle: Windows found a
//   problem with the device or its driver; down arrow: turned off), read as a search showed them: the pages refused a
//   direct read.
// https://support.microsoft.com/en-us/windows/hardware/drivers/automatically-get-recommended-and-updated-hardware-drivers
//   and /it-it/ (optional driver updates on Windows 11 and Windows 10, not installed automatically; "Opzioni avanzate",
//   "Aggiornamenti facoltativi", "Visualizza aggiornamenti facoltativi", "Scarica e installa")
// https://support.microsoft.com/en-us/windows/hardware/drivers/update-drivers-through-device-manager-in-windows and /it-it/
//   (Update driver, Uninstall device, Windows reinstalls the driver after a restart, drivers only from the maker's site)
// https://support.microsoft.com/en-us/windows/experience/find-information-about-your-windows-device (Settings > System >
//   About shows the model; the Italian name "Informazioni su" as a search showed it)
// Italian name not confirmed on a Microsoft page: the Generale tab.
// What Fettle shows follows crates/fettle-verdicts and crates/fettle-collect; the receipt's new lines are described, not
// quoted.
import type { Guide } from "../guides.ts";

const guide: Guide = {
  slug: "device-problems",
  en: {
    title: "What does the yellow mark in Device Manager mean? — Fettle",
    description: "What the yellow mark in Windows' Device Manager means, how to find the code behind it, what codes 10, 28, 43 and 22 say, and where to get the right driver.",
    summary: "How to find the code behind the mark, what the common ones mean, and where to get the right driver.",
    kicker: "Guide",
    h1: "What does the yellow mark in Device Manager mean?",
    intro: "A yellow triangle with an exclamation mark means Windows has found a problem with a device or with its driver, the software that makes it work. Often the fix is a driver that Windows Update or the PC maker already has.",
    sections: [
      {
        h: "What the mark means",
        p: [
          "Device Manager lists the parts Windows knows about, from the graphics card to the touchpad. The yellow mark goes next to the ones with a problem. The rest of the PC can keep working normally, and sometimes you'd never notice without looking.",
          "A small down arrow is a different sign: the device is switched off. That's usually on purpose.",
        ],
      },
      {
        h: "Find the code",
        p: ["Behind every mark there's a message with a number, and the number tells you what to do next. You don't need administrator rights to read it."],
        steps: [
          "Right-click Start and choose Device Manager.",
          "Look for the yellow mark. If a group is closed, select the arrow beside it to open it.",
          "Right-click the marked device and choose Properties.",
          "In the General tab, read the text under Device status. The code is at the end, in brackets.",
        ],
      },
      {
        h: "The common codes",
        p: [
          "Code 28: no driver is installed. It's common after reinstalling Windows, and the device may be listed as unknown. The right driver fixes it.",
          "Code 10: the device can't start. Try a restart first, then a newer driver.",
          "Code 43: Windows stopped the device because it reported a problem. It can be the driver or the device itself. If it's something you plug in, try another port or another PC: if it fails there too, the device is probably faulty.",
          "Code 14: the device needs a restart to finish setting up.",
          "Code 22: the device was switched off in Device Manager. If that was on purpose, leave it. To turn it back on, right-click it and choose Enable device.",
        ],
      },
      {
        h: "What to do, in this order",
        p: ["Check after each step: when the mark is gone, you're done."],
        steps: [
          "Restart the PC. If the device plugs in, unplug it, wait a moment and plug it back in.",
          "On Windows 11, open Settings > Windows Update > Advanced options > Optional updates. If there's a driver for the device, select it, choose Download and install, then restart. Windows doesn't install optional drivers by itself.",
          "On Windows 10, open Settings > Update & Security > Windows Update, check for updates and choose View optional updates if it appears.",
          "If there's nothing there, go to the PC maker's site and look for the drivers for your exact model, which is in Settings > System > About. For something you bought separately, use the site of the company that made it.",
          "If the mark stays, right-click the device, choose Uninstall device and restart: Windows tries to install the driver again. Don't do this with the keyboard, mouse or touchpad you're using.",
        ],
      },
      {
        h: "What to avoid, and when to ask for help",
        p: [
          "Avoid sites and programs that promise every driver in one go. Microsoft's advice is to download drivers only from the manufacturer's own site.",
          "If the device works and you never have trouble with it, there's no hurry. If it still shows code 10 or 43 with the right driver, the part may be faulty: ask the maker or a technician, and give them the code.",
        ],
      },
      {
        h: "How Fettle shows it",
        p: [
          "Fettle asks Windows which devices have a problem and puts them on one line of the receipt, with the next step under it and a plain reason for each in the details. If a device only needs a restart, it says that instead. Devices switched off on purpose or not plugged in are left out.",
          "Some devices carry a name you gave them, like a phone. The receipt shows only what kind of device it is, never that name. Fettle doesn't install or update drivers: you decide what to do.",
        ],
      },
    ],
  },
  it: {
    title: "Cosa vuol dire il simbolo giallo in Gestione dispositivi? — Fettle",
    description: "Cosa vuol dire il simbolo giallo in Gestione dispositivi di Windows, come trovare il codice, cosa dicono i codici 10, 28, 43 e 22 e dove prendere il driver giusto.",
    summary: "Come trovare il codice dietro il simbolo, cosa vogliono dire i più comuni e dove prendere il driver giusto.",
    kicker: "Guida",
    h1: "Cosa vuol dire il simbolo giallo in Gestione dispositivi?",
    intro: "Un triangolo giallo con il punto esclamativo vuol dire che Windows ha trovato un problema con un dispositivo o con il suo driver, il software che lo fa funzionare. Spesso basta un driver che Windows Update o il produttore del PC hanno già.",
    sections: [
      {
        h: "Cosa vuol dire il simbolo",
        p: [
          "Gestione dispositivi elenca i componenti che Windows conosce, dalla scheda video al touchpad. Il simbolo giallo compare accanto a quelli con un problema. Il resto del PC può continuare a funzionare normalmente, e a volte non te ne accorgeresti nemmeno.",
          "Una piccola freccia verso il basso è un'altra cosa: il dispositivo è disattivato. Di solito è una scelta voluta.",
        ],
      },
      {
        h: "Trova il codice",
        p: ["Dietro ogni simbolo c'è un messaggio con un numero, e il numero ti dice cosa fare. Per leggerlo non servono permessi di amministratore."],
        steps: [
          "Fai clic destro su Start e scegli Gestione dispositivi.",
          "Cerca il simbolo giallo. Se un gruppo è chiuso, aprilo con la freccia accanto al nome.",
          "Fai clic destro sul dispositivo segnato e scegli Proprietà.",
          "Nella scheda Generale leggi il testo sotto Stato dispositivo. Il codice è alla fine, tra parentesi.",
        ],
      },
      {
        h: "I codici più comuni",
        p: [
          "Codice 28: non è installato nessun driver. Capita spesso dopo aver reinstallato Windows, e il dispositivo può comparire come sconosciuto. Si risolve con il driver giusto.",
          "Codice 10: il dispositivo non riesce ad avviarsi. Prova prima a riavviare il PC, poi con un driver più recente.",
          "Codice 43: Windows ha fermato il dispositivo perché ha segnalato un problema. Può dipendere dal driver o dal dispositivo stesso. Se è qualcosa che si collega al PC, prova un'altra porta o un altro PC: se non va neanche lì, probabilmente è guasto.",
          "Codice 14: il dispositivo ha bisogno di un riavvio per completare la configurazione.",
          "Codice 22: il dispositivo è stato disattivato in Gestione dispositivi. Se è una scelta voluta, lascialo così. Per riattivarlo, fai clic destro e scegli Abilita dispositivo.",
        ],
      },
      {
        h: "Cosa fare, in quest'ordine",
        p: ["Controlla dopo ogni passo: quando il simbolo sparisce, hai finito."],
        steps: [
          "Riavvia il PC. Se il dispositivo si collega con un cavo, staccalo, aspetta un attimo e ricollegalo.",
          "Su Windows 11 apri Impostazioni > Windows Update > Opzioni avanzate > Aggiornamenti facoltativi. Se c'è un driver per il dispositivo, selezionalo, scegli Scarica e installa, poi riavvia. Windows non installa da solo i driver facoltativi.",
          "Su Windows 10 apri Impostazioni > Aggiornamento e sicurezza > Windows Update, verifica se ci sono aggiornamenti e scegli Visualizza aggiornamenti facoltativi, se compare.",
          "Se lì non c'è niente, vai sul sito del produttore del PC e cerca i driver per il tuo modello esatto, che trovi in Impostazioni > Sistema > Informazioni su. Per un dispositivo comprato a parte, usa il sito di chi lo produce.",
          "Se il simbolo resta, fai clic destro sul dispositivo, scegli Disinstalla dispositivo e riavvia: Windows prova a installare di nuovo il driver. Non farlo con la tastiera, il mouse o il touchpad che stai usando.",
        ],
      },
      {
        h: "Cosa evitare, e quando chiedere aiuto",
        p: [
          "Evita i siti e i programmi che promettono tutti i driver in un colpo solo. Microsoft consiglia di scaricare i driver soltanto dal sito ufficiale del produttore.",
          "Se il dispositivo funziona e non ti dà mai problemi, non c'è fretta. Se con il driver giusto mostra ancora il codice 10 o 43, il componente potrebbe essere guasto: chiedi al produttore o a un tecnico, e digli il codice.",
        ],
      },
      {
        h: "Come lo mostra Fettle",
        p: [
          "Fettle chiede a Windows quali dispositivi hanno un problema e li riunisce in una riga dello scontrino, con sotto cosa fare e, nei dettagli, un motivo semplice per ognuno. Se a un dispositivo serve solo un riavvio, dice quello. I dispositivi disattivati di proposito o non collegati non compaiono.",
          "Alcuni dispositivi, come un telefono, hanno un nome che hai scelto tu. Lo scontrino indica solo di che tipo di dispositivo si tratta, mai quel nome. Fettle non installa e non aggiorna driver: decidi tu cosa fare.",
        ],
      },
    ],
  },
};

export default guide;
