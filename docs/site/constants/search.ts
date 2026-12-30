const appId = 'SNB9MIQMWS';
const searchKey = '52773430b6f61a807e7704bda6f3829b';
const index = 'exact_docs';

// Browser scripts import this one, so that their bundles leave out `workerKey`.
export const clientSearch = { appId, searchKey, index };

export const search = {
  appId,
  searchKey,
  workerKey: 'fa77642118f2abb7b807f6a929e98447',
  index,
};
