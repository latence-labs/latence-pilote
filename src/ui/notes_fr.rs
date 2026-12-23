//! French labels and notes for the drivers of the `etw-dpc` catalog.
//!
//! The catalog is English-only; anything missing here falls back to the original text.

use crate::model::Lang;
use etw_dpc::{lookup_driver, DriverStats};
use std::borrow::Cow;

/// `(driver_name, label, note)`.
type Entry = (&'static str, &'static str, &'static str);

/// Localized `(label, note)` of a driver.
pub fn describe(driver: &DriverStats, lang: Lang) -> (Cow<'_, str>, Cow<'_, str>) {
    if lang == Lang::Fr {
        if let Some((_, label, note)) = lookup(&driver.driver_name) {
            return (Cow::Borrowed(label), Cow::Borrowed(note));
        }
        if driver.driver_name == "unknown" {
            return (
                Cow::Borrowed("Routine noyau non résolue"),
                Cow::Borrowed("L'adresse ne correspond à aucun module chargé pendant la capture."),
            );
        }
        if lookup_driver(&driver.driver_name).is_none() {
            return (
                Cow::Borrowed("Pilote noyau"),
                Cow::Borrowed("Pilote système ou tiers absent du catalogue."),
            );
        }
    }
    (Cow::Borrowed(&driver.label), Cow::Borrowed(&driver.note))
}

fn lookup(driver_name: &str) -> Option<&'static Entry> {
    ENTRIES
        .iter()
        .find(|(name, _, _)| name.eq_ignore_ascii_case(driver_name))
}

#[rustfmt::skip]
const ENTRIES: &[Entry] = &[
    // GPU et affichage
    ("nvlddmkm.sys", "Pilote graphique NVIDIA", "Pics souvent liés à un pilote ancien, aux transitions d'économie d'énergie ou aux interruptions héritées."),
    ("nvvhci.sys", "Contrôleur hôte virtuel NVIDIA", "Pilote de périphérique virtuel NVIDIA ; une installation minimale du pilote GPU supprime souvent les pics."),
    ("nvpcf.sys", "Contrôleurs de plateforme NVIDIA", "Gère Dynamic Boost et l'énergie GPU des portables ; mettre à jour les pilotes GPU et chipset."),
    ("amdkmdag.sys", "Pilote graphique AMD Radeon", "Souvent lié à la version du pilote, aux mises en veille ULPS ou à l'économie d'énergie PCIe."),
    ("amdkmdap.sys", "Pilote d'affichage AMD Radeon", "Composant d'affichage AMD ; vérifier la présence d'une version Radeon WHQL récente."),
    ("atikmdag.sys", "Pilote graphique AMD Radeon (ancien)", "Ancien pilote WDDM AMD ; vérifier la version WHQL et les réglages d'alimentation PCIe."),
    ("amdfendr.sys", "AMD Crash Defender", "Surveille les réinitialisations du GPU AMD ; mettre à jour le logiciel Radeon si les pics persistent."),
    ("igdkmd64.sys", "Pilote graphique Intel (UHD / Iris)", "GPU intégré Intel ; mettre à jour le pilote ou vérifier sur quel GPU l'écran est branché."),
    ("igdkmdn64.sys", "Pilote graphique Intel (Arc / Xe)", "Pilote Intel Arc/Xe ; des pics élevés indiquent généralement une version ancienne."),
    ("igdkmdnd64.sys", "Pilote graphique Intel (Xe2 / Battlemage)", "Pilote des GPU Intel Arc/Core Ultra récents ; garder le pilote graphique à jour."),
    ("dxgkrnl.sys", "Noyau graphique DirectX", "Coordonne pilotes GPU, MPO et HAGS ; les pics reflètent en général le pilote d'affichage."),
    ("dxgmms2.sys", "Gestionnaire de mémoire graphique DirectX", "Gère allocations et pagination de la VRAM ; des pics peuvent apparaître quand elle est saturée."),
    ("watchdog.sys", "Chien de garde vidéo Windows", "Surveille les blocages du pilote d'affichage (TDR) ; les pics suivent un gel GPU ou un changement de mode."),
    ("monitor.sys", "Pilote de moniteur Windows", "Gère l'EDID et les branchements d'écran ; pics possibles lors des reconnexions DP/HDMI."),
    ("basicdisplay.sys", "Pilote d'affichage de base Microsoft", "Pilote logiciel de secours ; installer le pilote GPU du fabricant s'il est actif."),
    // Réseau
    ("ndis.sys", "Pile réseau Windows NDIS", "Relie Windows aux cartes réseau ; vérifier Energy-Efficient Ethernet et la modération d'interruptions."),
    ("tcpip.sys", "Pile TCP/IP Windows", "Traite les paquets réseau ; pics souvent corrélés à un filtre VPN ou à un pilote réseau ancien."),
    ("afd.sys", "Pilote de fonctions auxiliaires Windows (AFD)", "Couche noyau de Winsock ; pics souvent dus à un pare-feu, un VPN ou de fortes E/S."),
    ("netio.sys", "Sous-système d'E/S réseau Windows", "Infrastructure réseau commune à TCP/IP et aux pilotes de filtrage WFP."),
    ("fwpkclnt.sys", "Plateforme de filtrage Windows (WFP)", "Utilisé par les pare-feu, clients VPN et l'inspection réseau des antivirus."),
    ("wfplwfs.sys", "Filtre de couche MAC WFP", "Filtre réseau léger ; pics corrélés aux règles de pare-feu ou de VPN tiers."),
    ("nwifi.sys", "Filtre Wi-Fi natif Windows", "Traite la couche MAC 802.11 ; la recherche de réseaux en arrière-plan peut créer des pics DPC périodiques."),
    ("vwififlt.sys", "Filtre Wi-Fi virtuel", "Prend en charge Wi-Fi Direct et le point d'accès mobile au-dessus de la carte sans fil."),
    ("rtwlanu.sys", "Pilote Wi-Fi USB Realtek", "Les adaptateurs Wi-Fi USB produisent souvent des pics pendant la recherche de canaux."),
    ("rtwlane.sys", "Pilote Wi-Fi PCIe Realtek", "Mettre à jour le pilote WLAN du fabricant et vérifier l'économie d'énergie sans fil."),
    ("rtwlane6.sys", "Pilote Wi-Fi 6 PCIe Realtek", "Un pilote WLAN à jour et moins de recherches d'itinérance réduisent les pics."),
    ("rtwlane602.sys", "Pilote Wi-Fi 6E/7 PCIe Realtek", "Mettre à jour depuis le site du fabricant et vérifier l'économie d'énergie WLAN."),
    ("netwtw08.sys", "Pilote Wi-Fi Intel (série 9000 / AC)", "Ancienne carte Wi-Fi Intel ; installer la dernière version Intel PROSet prise en charge."),
    ("netwtw10.sys", "Pilote Wi-Fi Intel (AX200 / AX201)", "Garder le pilote Intel à jour ; les recherches en arrière-plan peuvent causer de brefs pics."),
    ("netwtw12.sys", "Pilote Wi-Fi Intel (AX210 / AX211)", "Les anciennes versions AX210/AX211 peuvent produire des pics lors des changements de canal."),
    ("netwtw14.sys", "Pilote Wi-Fi 6E/7 Intel (BE200 / AX211)", "Vérifier l'économie d'énergie MIMO/U-APSD et garder le pilote à jour."),
    ("mtkwl6ex.sys", "Pilote Wi-Fi MediaTek / AMD RZ616", "Module Wi-Fi 6E courant sur AM5 ; vérifier les mises à jour WLAN du fabricant de la carte mère."),
    ("mtkwl1.sys", "Pilote Wi-Fi 7 PCIe MediaTek", "Pilote Wi-Fi 7 (MT7925/MT7927) ; garder les pilotes WLAN de la carte mère à jour."),
    ("qcwlan64.sys", "Pilote Wi-Fi Qualcomm FastConnect", "Cartes Qualcomm WCN685x/WCN785x ; vérifier les mises à jour et les réglages d'itinérance."),
    ("qcamain10x64.sys", "Pilote sans fil Qualcomm Atheros", "Wi-Fi Atheros ; recherches en arrière-plan et économie d'énergie peuvent augmenter la latence DPC."),
    ("bcmdhd64.sys", "Pilote Wi-Fi Broadcom", "Adaptateur 802.11 Broadcom ; vérifier les mises à jour et la gestion de l'alimentation."),
    ("rt640x64.sys", "Pilote Ethernet Gigabit PCIe Realtek", "Désactiver Energy-Efficient Ethernet (EEE) et mettre à jour le pilote Realtek."),
    ("rt25cx21x64.sys", "Pilote Ethernet 2,5 Gbit/s Realtek", "Mettre à jour le pilote NetAdapterCx et désactiver l'économie d'énergie EEE."),
    ("rtux64w10.sys", "Pilote Ethernet USB Realtek", "Adaptateur USB vers Ethernet ; vérifier la suspension sélective USB et l'option EEE."),
    ("e1d68x64.sys", "Pilote Ethernet Intel I219-V", "Vérifier les options EEE/Ultra Low Power et mettre à jour le pilote filaire Intel."),
    ("e1r68x64.sys", "Pilote Ethernet Intel I211 / I350", "Pilote NDIS filaire Intel ; vérifier la modération d'interruptions et l'option EEE."),
    ("e2fn.sys", "Pilote 2,5 Gbit/s Intel I225 / I226", "Pics connus lorsque EEE est actif ou que le pilote ou le firmware est ancien."),
    ("e2f.sys", "Pilote Ethernet Intel I225 / I226", "Pilote NDIS I225/I226 ; installer la version Intel récente et désactiver EEE."),
    ("aqnic650.sys", "Pilote 10 Gbit/s Marvell / Aquantia", "Ethernet multi-gigabit ; vérifier le firmware et le regroupement des interruptions."),
    ("kfeco10x64.sys", "Pilote réseau Killer", "Le filtrage de paquets du centre de contrôle ajoute un surcoût ; préférer le pilote INF seul."),
    ("wintun.sys", "Tunnel VPN de couche 3 Wintun", "Utilisé par WireGuard et les VPN récents ; les pics suivent le débit chiffré."),
    ("tap0901.sys", "Carte réseau virtuelle OpenVPN TAP", "Ancien adaptateur virtuel de couche 2 ; Wintun/DCO a généralement un coût DPC plus faible."),
    // Audio
    ("hdaudbus.sys", "Bus High Definition Audio", "Pilote l'audio intégré et HDMI/DP ; désactiver les sorties audio HDMI inutilisées."),
    ("hdaudio.sys", "Pilote HD Audio Microsoft", "Pilote générique Windows pour les codecs intégrés et l'audio des écrans."),
    ("portcls.sys", "Pilote de classe audio Windows", "Classe audio du noyau ; des pics élevés peuvent causer coupures ou craquements."),
    ("drmk.sys", "Pilote audio DRM du noyau Windows", "Complément de portcls.sys pour les flux audio protégés."),
    ("rtkv64.sys", "Pilote audio Realtek", "Audio Realtek intégré ; mettre à jour depuis le fabricant de la carte mère ou la dernière version UAD."),
    ("rtkvhd64.sys", "Pilote Realtek HD Audio", "Les anciennes versions ou les suites DSP fournies avec peuvent allonger les DPC."),
    ("nvhda64v.sys", "Pilote audio HDMI / DisplayPort NVIDIA", "Audio des écrans via le GPU ; désactiver les sorties inutilisées en cas de pics."),
    ("nvvad64v.sys", "Périphérique audio virtuel NVIDIA", "Pilote audio virtuel installé avec NVIDIA Broadcast ou ShadowPlay."),
    ("intcaudiobus.sys", "Bus audio Intel Smart Sound", "Bus audio DSP Intel SST des portables ; vérifier les mises à jour du BIOS et du pilote SST."),
    ("usbaudio.sys", "Pilote USB Audio 1.0 Windows", "Brancher DAC et casques USB directement à l'arrière de la carte mère et vérifier la veille USB."),
    ("usbaudio2.sys", "Pilote USB Audio 2.0 Windows", "Préférer le pilote du fabricant et ne pas partager le contrôleur avec un périphérique à haute fréquence."),
    ("ksthunk.sys", "Passerelle Kernel Streaming Windows", "Relie les applications 32/64 bits aux pilotes audio et de capture."),
    ("ks.sys", "Pilote Kernel Streaming Windows", "Infrastructure audio/vidéo utilisée par les interfaces audio et les cartes d'acquisition."),
    ("focusriteusbaudio.sys", "Pilote USB Audio / ASIO Focusrite", "Interfaces Scarlett/Clarett ; vérifier la taille du tampon et utiliser un port USB dédié."),
    ("rusbaudio.sys", "Pilote USB Audio 2.0 Thesycon / OEM", "Pilote ASIO courant pour DAC USB ; éviter les hubs partagés avec un périphérique à haute fréquence."),
    ("steinbergusb.sys", "Pilote audio USB Steinberg / Yamaha", "Interface USB ASIO ; vérifier la fréquence d'échantillonnage et l'alimentation USB."),
    ("cthda.sys", "Pilote Creative Sound Blaster HD Audio", "Carte son Creative PCIe ou intégrée ; vérifier les mises à jour et les effets DSP."),
    ("vbaudio_cable64_win7.sys", "Câble virtuel VB-Audio", "Routage audio virtuel ; des fréquences d'échantillonnage différentes augmentent la charge audio du noyau."),
    ("steelseries_sonar_vad.sys", "Pilote audio virtuel SteelSeries Sonar", "Routage DSP virtuel ; tester avec Sonar désactivé si des pics DPC audio apparaissent."),
    // USB et entrées
    ("usbxhci.sys", "Contrôleur hôte USB 3.x (xHCI)", "Récepteurs à haute fréquence, webcams chargées ou suspension sélective USB peuvent causer des pics."),
    ("ucx01000.sys", "Extension de contrôleur USB Windows", "Couche d'extension xHCI ; séparer souris à haute fréquence et audio USB sur des hubs racine différents."),
    ("usbhub3.sys", "Hub racine USB 3.x", "Vérifier les hubs externes non alimentés et garder les pilotes chipset à jour."),
    ("usbccgp.sys", "Pilote parent composite USB", "Gère les périphériques USB à plusieurs interfaces (casques avec boutons, récepteurs, webcams)."),
    ("hidclass.sys", "Pilote de classe HID", "Gère souris, claviers et contrôleurs RGB USB ; une fréquence de 8 kHz augmente la charge."),
    ("hidusb.sys", "Miniport HID USB", "Transporte les rapports HID USB ; une fréquence élevée multiplie les interruptions."),
    ("mouclass.sys", "Pilote de classe souris", "Traite les paquets du pointeur ; une activité élevée est normale avec une souris 4 à 8 kHz."),
    ("mouhid.sys", "Filtre de souris HID", "Traduit les rapports HID de la souris en événements Windows."),
    ("kbdclass.sys", "Pilote de classe clavier", "Traite les paquets clavier ; vérifier le firmware des claviers à haute fréquence en cas de pics."),
    ("kbdhid.sys", "Filtre de clavier HID", "Traduit les rapports de clavier USB/Bluetooth en événements d'entrée."),
    ("i8042prt.sys", "Port clavier et souris PS/2", "Contrôleur PS/2 hérité, ou clavier et pavé tactile internes des portables."),
    ("bthport.sys", "Pilote de port Bluetooth Windows", "Cœur de la pile Bluetooth ; recherche d'appareils et reconnexions peuvent déclencher des pics DPC."),
    ("ibtusb.sys", "Pilote Bluetooth Intel", "Adaptateur Bluetooth USB Intel ; à mettre à jour en même temps que le Wi-Fi Intel."),
    // Stockage
    ("stornvme.sys", "Pilote de stockage NVMe Microsoft", "Vérifier le firmware et la température du SSD, ainsi que l'économie d'énergie PCIe."),
    ("storport.sys", "Pilote de port de stockage Windows", "Pics fréquents lors de fortes écritures ou avec un pilote de contrôleur ancien."),
    ("storahci.sys", "Pilote SATA AHCI standard Microsoft", "Contrôleur SATA ; vérifier l'état du disque et la gestion d'énergie du lien (HIPM/DIPM)."),
    ("iastorvd.sys", "Pilote de stockage Intel RST / VMD", "Mettre à jour Intel Rapid Storage / VMD depuis le site du fabricant."),
    ("iastorac.sys", "Pilote Intel Rapid Storage", "Ancien pilote SATA/RAID Intel ; vérifier la version RST et l'économie d'énergie du lien."),
    ("secnvme.sys", "Contrôleur NVMe Samsung", "Pilote des anciens SSD Samsung ; vérifier le firmware et la limitation thermique."),
    ("rcraid.sys", "Pilote de stockage AMD RAIDXpert2", "Contrôleur RAID AMD ; mettre à jour les pilotes chipset et RAID en cas de pics."),
    ("ntfs.sys", "Système de fichiers NTFS", "Pics souvent simultanés à l'indexation, une analyse antivirus ou un disque saturé."),
    ("fltmgr.sys", "Gestionnaire de filtres de fichiers Windows", "Héberge les filtres antivirus, de synchronisation cloud et de chiffrement ; examiner les filtres attachés."),
    ("wdfilter.sys", "Filtre de fichiers Microsoft Defender", "Analyse antivirus en temps réel ; pics lors de l'analyse de grosses archives ou de compilations."),
    ("classpnp.sys", "Pilote de classe de stockage PnP", "Couche de stockage commune ; les pics reflètent souvent des relectures ou des files d'E/S."),
    ("disk.sys", "Pilote de classe disque Windows", "Pilote de disque par blocs ; vérifier l'état SMART si des pics surviennent au repos."),
    ("volsnap.sys", "Pilote de cliché instantané de volume", "Actif lors de la création de points de restauration et des sauvegardes."),
    // Système
    ("acpi.sys", "Gestion d'énergie et firmware ACPI", "Origine généralement firmware ou matérielle (BIOS/EC, relevés de température ou de batterie)."),
    ("wdf01000.sys", "Infrastructure de pilotes noyau (WDF)", "Composant partagé ; les pics viennent en général d'un pilote WDF tiers."),
    ("ntoskrnl.exe", "Noyau Windows NT", "Ordonnanceur et répartiteur d'interruptions ; reflète souvent les états C ou le BIOS."),
    ("hal.dll", "Couche d'abstraction matérielle (HAL)", "Gère les horloges matérielles et le routage des interruptions ; vérifier la version du BIOS."),
    ("pci.sys", "Pilote de bus PCI Express", "Gère l'énumération PCIe, le routage MSI/MSI-X et les transitions d'énergie ASPM."),
    ("cls.sys", "Pilote de journalisation commune", "Journalisation du noyau ; des pics persistants peuvent indiquer un disque très sollicité."),
    ("clfs.sys", "Système de fichiers journaux communs (CLFS)", "Journalisation transactionnelle ; de brefs pics sont possibles lors de fortes écritures."),
    ("amdppm.sys", "Gestion d'énergie des processeurs AMD", "États d'énergie du CPU ; vérifier les pilotes chipset AMD et la version AGESA du BIOS."),
    ("intelppm.sys", "Gestion d'énergie des processeurs Intel", "États d'énergie du CPU (Speed Shift, états C) ; vérifier les mises à jour chipset et BIOS."),
    ("dptf_cpu.sys", "Pilote CPU Intel Dynamic Tuning (DPTF)", "Limites thermiques et d'énergie des portables ; mettre à jour firmware et DPTF réduit les pics."),
    ("esif_lf.sys", "Intel Innovation Platform Framework (IPF)", "Politiques thermiques et d'énergie des portables ; vérifier les mises à jour chipset/IPF du fabricant."),
    ("amdpsp.sys", "Pilote du processeur de sécurité AMD", "Interface avec le fTPM/PSP AMD ; d'anciens BIOS AGESA avaient des saccades fTPM connues."),
    ("tpm.sys", "Pilote du module TPM", "Interface TPM matérielle ou firmware ; vérifier le BIOS si des pics périodiques apparaissent."),
    ("win32kbase.sys", "Sous-système Win32k de base", "Fenêtrage et entrées de base de Windows en mode noyau."),
    ("win32kfull.sys", "Sous-système Win32k complet", "Gère la composition du bureau, GDI et la distribution des entrées brutes."),
    ("ci.dll", "Intégrité du code Windows", "Vérifie les signatures (HVCI/VBS) ; pics possibles au chargement de modules."),
    ("cng.sys", "Cryptographie Windows (CNG)", "Primitives cryptographiques du noyau utilisées par TLS, BitLocker et la signature de code."),
    ("vmbusr.sys", "Pilote racine Hyper-V VMBus", "Actif lorsque Hyper-V, WSL2 ou la virtualisation VBS/HVCI est activé."),
    // Anti-triche
    ("vgk.sys", "Anti-triche Riot Vanguard", "Anti-triche noyau ; des pics occasionnels sont normaux au lancement des jeux."),
    ("bedaisy.sys", "Anti-triche BattlEye", "Anti-triche noyau ; se décharge automatiquement à la fermeture du jeu protégé."),
    ("easyanticheat_eos.sys", "Easy Anti-Cheat (EOS)", "Anti-triche noyau requis pendant l'exécution des jeux protégés."),
    ("easyanticheat.sys", "Easy Anti-Cheat (ancien)", "Ancien anti-triche noyau, actif pendant les sessions de jeu protégées."),
    ("faceit.sys", "Anti-triche FACEIT", "Anti-triche noyau actif tant que le client FACEIT est lancé."),
    ("eaanticheat.sys", "Anti-triche EA Javelin", "Anti-triche noyau des jeux EA, actif pendant les sessions protégées."),
    ("randgrid.sys", "Anti-triche RICOCHET", "Anti-triche noyau actif pendant les sessions Call of Duty protégées."),
    ("ace-base.sys", "Anti-Cheat Expert (ACE)", "Anti-triche noyau chargé par les jeux protégés par ACE."),
    // Surveillance matérielle
    ("winring0x64.sys", "Pilote de capteurs bas niveau WinRing0", "Utilisé par des outils de surveillance et RGB ; une lecture fréquente des capteurs peut allonger les DPC."),
    ("pawnio.sys", "Pilote d'accès matériel PawnIO", "Pilote de capteurs signé des outils de surveillance récents ; vérifier la fréquence de lecture."),
    ("hwinfo64a.sys", "Pilote de capteurs HWiNFO64", "Surveillance matérielle ; un intervalle de lecture très court peut augmenter les pics DPC."),
    ("ene.sys", "Contrôleur RGB ENE", "RGB de carte mère ou de RAM ; les animations lumineuses continues peuvent déclencher des pics DPC."),
    ("asio3.sys", "Pilote d'E/S système ASUS (AsIO3)", "Utilitaires de carte mère ASUS ; vérifier la fréquence de lecture d'Armoury Crate / AI Suite."),
    ("rtcore64.sys", "Pilote RivaTuner / MSI Afterburner", "Accès bas niveau au GPU ; la lecture de puissance ou de tension peut provoquer de brefs pics."),
    ("corsairvbusdriver.sys", "Bus virtuel Corsair iCUE", "Pilote de périphériques et RGB d'iCUE ; tester sans lecture des capteurs en arrière-plan."),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::testkit::driver;
    use etw_dpc::DRIVER_CATALOG;
    use std::collections::HashSet;

    #[test]
    fn every_catalog_entry_is_translated_exactly_once() {
        let catalog: HashSet<_> = DRIVER_CATALOG.iter().map(|e| e.driver_name).collect();
        let translated: HashSet<_> = ENTRIES.iter().map(|e| e.0).collect();
        assert_eq!(translated.len(), ENTRIES.len(), "duplicate translation");
        let missing: Vec<_> = catalog.difference(&translated).collect();
        let orphans: Vec<_> = translated.difference(&catalog).collect();
        assert!(missing.is_empty(), "missing: {missing:?}");
        assert!(orphans.is_empty(), "orphans: {orphans:?}");
    }

    #[test]
    fn untranslated_text_falls_back_to_english() {
        let mut d = driver("nvlddmkm.sys", 100, 10.0);
        assert_eq!(describe(&d, Lang::Fr).0, "Pilote graphique NVIDIA");
        assert_eq!(describe(&d, Lang::En).0, d.label);
        d.driver_name = "vendor.sys".into();
        assert_eq!(describe(&d, Lang::Fr).0, "Pilote noyau");
        assert_eq!(describe(&d, Lang::En).1, d.note);
    }
}
