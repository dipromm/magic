"""Política enmascarada y red auxiliar para los checkpoints PPO.

Extraído de match_checkpoints.py (archivado en el tag v0-antes-de-v2) sin cambiar los cuerpos.
Los checkpoints guardan state_dict, así que no dependen de la ruta de esta clase.
"""

from __future__ import annotations

import numpy as np
import torch
from tianshou.algorithm.modelfree.reinforce import ProbabilisticActorPolicy
from tianshou.data import Batch
from tianshou.utils.net.common import Net


class ObsExtractorNet(torch.nn.Module):
    def __init__(self, net: Net) -> None:
        super().__init__()
        self.net = net
        self.output_dim = net.get_output_dim()

    def get_output_dim(self) -> int:
        return self.output_dim

    def forward(self, obs, state=None, info=None):
        if hasattr(obs, "obs"):
            inner_obs = getattr(obs, "obs")
            if not isinstance(inner_obs, str):
                obs = inner_obs
        return self.net(obs, state=state, info=info)


class MaskedProbabilisticActorPolicy(ProbabilisticActorPolicy):
    def forward(self, batch, state=None):
        action_dist_input, hidden = self.actor(batch.obs, state=state, info=batch.info)
        mask = getattr(batch.obs, "mask", None)
        if mask is not None:
            mask_t = torch.as_tensor(mask, device=action_dist_input.device, dtype=action_dist_input.dtype)
            probs = action_dist_input
            probs = probs * mask_t
            probs_sum = probs.sum(dim=-1, keepdim=True)
            safe = probs_sum > 0
            if not bool(safe.all()):
                uniform = mask_t / (mask_t.sum(dim=-1, keepdim=True) + 1e-8)
                probs = torch.where(safe, probs / (probs_sum + 1e-8), uniform)
            else:
                probs = probs / (probs_sum + 1e-8)
            action_dist_input = probs
        dist = self.dist_fn(action_dist_input)
        act = dist.mode if self.deterministic_eval and not self.is_within_training_step else dist.sample()
        return Batch(logits=action_dist_input, act=act, state=hidden, dist=dist)


def act_from_obs(policy: ProbabilisticActorPolicy, obs: dict) -> int:
    o = torch.as_tensor(np.asarray(obs["obs"], dtype=np.float32)).unsqueeze(0)
    m = torch.as_tensor(np.asarray(obs["mask"], dtype=np.float32)).unsqueeze(0)
    batch = Batch(obs=Batch(obs=o, mask=m), info=Batch())
    with torch.no_grad():
        out = policy(batch)
    return int(out.act[0].item())
