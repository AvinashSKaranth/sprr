#!/usr/bin/env node
/**
 * Deployment runner supporting:
 *   compose  - Local / single-host Docker Compose (`docker compose up -d --build`)
 *   ssh      - Remote host / EC2 via SSH (`docker compose pull && docker compose up -d`)
 *   ecs      - AWS ECS / Fargate (`aws ecs update-service --force-new-deployment`)
 *   eks      - AWS EKS / Kubernetes (`kubectl rollout restart`)
 */
import { existsSync, readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';
import { parseEnv } from 'node:util';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);
const argValue = (prefix) => args.find((a) => a.startsWith(prefix))?.slice(prefix.length);

const envPath = resolve(root, '.env');
const fileEnv = existsSync(envPath) ? parseEnv(readFileSync(envPath, 'utf8')) : {};
const cfg = { ...fileEnv, ...process.env };

const target = (argValue('--target=') ?? cfg.DEPLOY_TARGET ?? 'compose').toLowerCase();

function run(cmd, cmdArgs) {
  console.log(`> ${cmd} ${cmdArgs.join(' ')}`);
  const res = spawnSync(cmd, cmdArgs, { cwd: root, stdio: 'inherit' });
  if (res.status !== 0) {
    process.exit(res.status ?? 1);
  }
}

function requireVar(name) {
  const val = cfg[name];
  if (!val) {
    console.error(`Missing required ${name} for deploy target "${target}". Set it in .env or environment.`);
    process.exit(1);
  }
  return val;
}

switch (target) {
  case 'compose': {
    run('docker', ['compose', 'up', '-d', '--build']);
    break;
  }
  case 'ssh': {
    const host = requireVar('DEPLOY_SSH_HOST');
    const port = cfg.DEPLOY_SSH_PORT || '22';
    const remotePath = cfg.DEPLOY_SSH_PATH || '/opt/sprr';
    const sshArgs = ['-p', port];
    if (cfg.DEPLOY_SSH_KEY) sshArgs.push('-i', cfg.DEPLOY_SSH_KEY);
    sshArgs.push(host, `cd ${remotePath} && docker compose pull && docker compose up -d --remove-orphans`);
    run('ssh', sshArgs);
    break;
  }
  case 'ecs': {
    const cluster = requireVar('ECS_CLUSTER');
    const service = requireVar('ECS_SERVICE');
    const ecsArgs = ['ecs', 'update-service', '--cluster', cluster, '--service', service, '--force-new-deployment'];
    if (cfg.AWS_REGION) ecsArgs.push('--region', cfg.AWS_REGION);
    run('aws', ecsArgs);
    break;
  }
  case 'eks': {
    const deployment = requireVar('K8S_DEPLOYMENT');
    const namespace = cfg.K8S_NAMESPACE || 'default';
    if (cfg.EKS_CLUSTER) {
      const kubeArgs = ['eks', 'update-kubeconfig', '--name', cfg.EKS_CLUSTER];
      if (cfg.AWS_REGION) kubeArgs.push('--region', cfg.AWS_REGION);
      run('aws', kubeArgs);
    }
    if (cfg.CONTAINER_REGISTRY && cfg.IMAGE_TAG) {
      const container = cfg.K8S_CONTAINER || cfg.IMAGE_NAME || 'sprr';
      const registry = cfg.CONTAINER_REGISTRY.replace(/\/+$/, '');
      const imageName = cfg.IMAGE_NAME || 'sprr';
      run('kubectl', ['set', 'image', `deployment/${deployment}`, `${container}=${registry}/${imageName}-backend:${cfg.IMAGE_TAG}`, '-n', namespace]);
    } else {
      run('kubectl', ['rollout', 'restart', `deployment/${deployment}`, '-n', namespace]);
    }
    run('kubectl', ['rollout', 'status', `deployment/${deployment}`, '-n', namespace]);
    break;
  }
  default:
    console.error(`Unknown DEPLOY_TARGET="${target}". Expected one of: compose, ssh, ecs, eks.`);
    process.exit(1);
}
