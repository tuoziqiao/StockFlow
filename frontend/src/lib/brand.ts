import { createContext, useContext } from 'react'

export const defaultBrand = '仓库管理平台'
export const BrandName = createContext(defaultBrand)
export function useBrand() {
  return useContext(BrandName)
}
