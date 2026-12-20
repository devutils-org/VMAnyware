// French strings, keyed by the English source text. Keep placeholders identical.
export const FR: Record<string, string> = {
  // Navigation
  "Application": "Application",
  "Machines": "Machines",
  "Terminal": "Terminal",
  "Library": "Bibliothèque",
  "Activity": "Activité",
  "Settings": "Réglages",
  "{count} in progress": "{count} en cours",

  // Machines
  "Running": "En marche",
  "Stopped": "Arrêtées",
  "Other": "Autres",
  "Container": "Conteneur",
  "Create environment": "Créer un environnement",
  "Refresh": "Actualiser",
  "Refreshing…": "Actualisation…",
  "Reading Proxmox…": "Lecture de Proxmox…",
  "{running} running · {stopped} stopped · updated {time}": "{running} en marche · {stopped} arrêtée(s) · mis à jour à {time}",
  "The list below is from the last successful read.": "La liste ci-dessous date de la dernière lecture réussie.",
  "Search machines": "Rechercher des machines",
  "Search by name, ID or node": "Nom, ID ou nœud",
  "Node": "Nœud",
  "All nodes": "Tous les nœuds",
  "Snapshots for {name}": "Snapshots de {name}",
  "Snapshots": "Snapshots",
  "Start {name}": "Démarrer {name}",
  "Start": "Démarrer",
  "Shut down {name}": "Éteindre {name}",
  "Shut down": "Éteindre",
  "No matching machines": "Aucune machine trouvée",
  "No machines yet": "Aucune machine pour l'instant",
  "Try another search.": "Essayez une autre recherche.",
  "Create an environment, or check what this API token can see.": "Créez un environnement, ou vérifiez ce que ce jeton d'API peut voir.",

  // Library
  "Templates": "Templates",
  "Template": "Template",
  "Container template": "Template de conteneur",
  "VM template": "Template de VM",
  "No templates visible to this API token.": "Aucun template visible avec ce jeton d'API.",

  // Activity
  "Not connected": "Non connecté",
  "Connect to your Proxmox server to follow what this device asked it to do.": "Connectez-vous à votre serveur Proxmox pour suivre ce que cet appareil lui a demandé.",

  // Settings
  "Proxmox server": "Serveur Proxmox",
  "Disconnect": "Se déconnecter",
  "Not connected.": "Non connecté.",
  "Connect to Proxmox": "Se connecter à Proxmox",

  // Terminal
  "New connection": "Nouvelle connexion",

  // Machine screen
  "This machine is no longer listed": "Cette machine n'apparaît plus",
  "Proxmox no longer shows machine {vmid} on {node} to this token.": "Proxmox n'affiche plus la machine {vmid} sur {node} pour ce jeton.",
  "Details": "Détails",
  "Type": "Type",
  "Virtual machine": "Machine virtuelle",
  "Processors": "Processeurs",
  "Memory": "Mémoire",
  "Unknown": "Inconnu",

  // Environments
  "Same machine as created · Proxmox power: {power}": "Même machine qu'à la création · état Proxmox : {power}",
  " · locked": " · verrouillée",
  " · configuration changed since creation": " · configuration modifiée depuis la création",
  "The visible VM does not match the retained identity. This ID now belongs to another machine.": "La VM visible ne correspond pas à l'identité enregistrée. Cet ID appartient maintenant à une autre machine.",
  "Not visible to this token on its node. That does not prove it was deleted.": "Invisible pour ce jeton sur son nœud. Cela ne prouve pas qu'elle a été supprimée.",
  "Observation unavailable. Check the network and permissions.": "Lecture impossible. Vérifiez le réseau et les permissions.",
  "Managed environments": "Environnements gérés",
  "Environment": "Environnement",
  "Environments": "Environnements",
  "Refresh environments": "Actualiser les environnements",
  "Machines VMAnyware created from a definition. A deleted one can be recreated from its saved definition.": "Les machines créées par VMAnyware à partir d'une définition. Une machine supprimée peut être recréée depuis sa définition enregistrée.",
  "Open the installed app to read saved environments.": "Ouvrez l'app installée pour lire les environnements enregistrés.",
  "Reading…": "Lecture…",
  "No environments yet. Create one from Machines with +.": "Aucun environnement pour l'instant. Créez-en un depuis Machines avec +.",
  "Incomplete creation retained for cleanup. It was never verified as ready.": "Création incomplète conservée pour nettoyage. Elle n'a jamais été vérifiée comme prête.",
  "Open terminal": "Ouvrir le terminal",
  "Check status": "Vérifier l'état",
  "Delete": "Supprimer",
  "Connect to this server to use it.": "Connectez-vous à ce serveur pour l'utiliser.",
  "Delete {name}?": "Supprimer {name} ?",
  "Checking that this machine can be deleted…": "Vérification que cette machine peut être supprimée…",
  "Nothing was changed. Fix the problem, for example shut the machine down, then try again.": "Rien n'a été modifié. Corrigez le problème, par exemple en éteignant la machine, puis réessayez.",
  "Continue deletion": "Reprendre la suppression",
  "Recreate from its definition": "Recréer depuis sa définition",
  "Definition and identity": "Définition et identité",
};
